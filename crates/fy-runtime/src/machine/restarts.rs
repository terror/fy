use super::*;

impl Vm {
  const MARGIN: usize = 1 << 12;
  const MAX_SHOWN: usize = 64;

  pub(super) fn calls(&self, frame: &Frame, depth: usize) -> Vec<Call> {
    let innermost = self.frames.len();

    iter::once((innermost, frame))
      .chain(self.frames.iter().enumerate().rev())
      .filter(|(_, frame)| {
        self.store.prototypes[frame.prototype].script.origin != Origin::Prelude
      })
      .take(Self::MAX_SHOWN)
      .map(|(index, frame)| {
        let prototype = &self.store.prototypes[frame.prototype];

        let script = &prototype.script;

        let function = self.store.roots[frame.base - 1];

        let position =
          prototype.spans[frame.position.previous()].position(&script.text);

        Call {
          frame: *frame,
          function: prototype.name.clone(),
          global: self.store.globals.position(|value| *value == function),
          index,
          name: script.name.clone(),
          position,
          restartable: index >= depth && !prototype.toplevel,
          text: script
            .text
            .lines()
            .nth(position.0 - 1)
            .unwrap_or_default()
            .into(),
          variables: self.variables(frame),
        }
      })
      .collect()
  }

  fn finish(&mut self, call: &Call, value: Value, depth: usize) -> Resumption {
    self.store.roots.truncate(call.frame.base - 1);
    self.store.roots.push(value);
    self.frames.truncate(call.index);

    if self.frames.len() == depth {
      Resumption::Finish
    } else {
      Resumption::Continue(self.frames.pop().unwrap())
    }
  }

  pub(crate) fn monitored<T>(
    &mut self,
    f: impl FnOnce(&dyn Monitor, &mut Scope) -> T,
  ) -> Option<T> {
    let monitor = self.monitor.clone()?;

    let suspension = Suspension {
      busy: true,
      ..Suspension::default()
    };

    let guard = Guard::new(self, suspension, Suspension::swap);

    Some(guard.target.scope(|scope| f(monitor.as_ref(), scope)))
  }

  pub(super) fn pause(
    &mut self,
    error: &Error,
    frame: &Frame,
    depth: usize,
  ) -> Resumption {
    if self.aborted
      || self.monitor.is_none()
      || !self.handlers.is_empty()
      || error.is_fatal()
      || matches!(error, Error::Syntax { .. })
      || self.frames.len() + Self::MARGIN > Self::MAX_FRAMES
      || self.store.roots.len() + Self::MARGIN > Self::MAX_ROOTS
    {
      return Resumption::Abort;
    }

    let calls = self.calls(frame, depth);

    if !calls.iter().any(|call| call.restartable) {
      return Resumption::Abort;
    }

    let mut failure = None::<Error>;

    loop {
      let restart = self
        .monitored(|monitor, scope| {
          monitor.pause(scope, failure.as_ref().unwrap_or(error), &calls)
        })
        .unwrap_or(Restart::Abort);

      let result = match restart {
        Restart::Abort => {
          self.aborted = true;
          return Resumption::Abort;
        }
        Restart::Retry(index) => Self::restartable(&calls, index)
          .and_then(|call| self.retry(call, depth)),
        Restart::Return(index, root) => Self::restartable(&calls, index)
          .and_then(|call| {
            let value = self.store.unroot(&root)?;

            Ok(self.finish(call, value, depth))
          }),
      };

      match result {
        Ok(resumption) => return resumption,
        Err(error) => failure = Some(error),
      }
    }
  }

  pub(crate) fn read(&self, place: Place) -> Value {
    let value = match place {
      Place::Capture { capture, closure } => {
        match self.store.heap.get(self.store.roots[closure].address()) {
          Object::Closure { captures, .. } => captures[capture.index()],
          _ => unreachable!("functions that capture are closures"),
        }
      }
      Place::Root(index) => self.store.roots[index],
    };

    match value.unpack() {
      Unpacked::Object(address)
        if let Object::Cell(value) = self.store.heap.get(address) =>
      {
        value
      }
      _ => value,
    }
  }

  fn restartable(calls: &[Call], index: usize) -> Result<&Call> {
    calls
      .get(index)
      .filter(|call| call.restartable)
      .context(error::NotRestartable)
  }

  fn retry(&mut self, call: &Call, depth: usize) -> Result<Resumption> {
    let Frame {
      base, prototype, ..
    } = call.frame;

    let prototype = &self.store.prototypes[prototype];

    let inputs = self.store.inputs.get(base).unwrap();

    let (arguments, values): (Vec<Argument>, Vec<Value>) =
      iter::repeat_n(Argument::Positional, prototype.positional)
        .chain(prototype.rest.then_some(Argument::Spread))
        .chain(
          prototype
            .labels
            .iter()
            .map(|(name, _)| Argument::Label(*name)),
        )
        .zip(inputs.iter().copied())
        .filter(|(_, value)| *value != Value::UNDEFINED)
        .unzip();

    let function = call.global.map_or(self.store.roots[base - 1], |global| {
      self.store.globals[global]
    });

    let height = self.store.roots.len();

    self.store.roots.push(function);
    self.store.roots.extend(values);

    let shape = CallShape {
      arguments,
      name: None,
    };

    match self.prepare(height + 1, Some(&shape), Some(base)) {
      Err(error) => {
        self.store.roots.truncate(height);
        Err(error)
      }
      Ok(None) => {
        let value = self.store.pop();
        Ok(self.finish(call, value, depth))
      }
      Ok(Some(frame)) => {
        self.frames.truncate(call.index);
        Ok(Resumption::Continue(frame))
      }
    }
  }

  fn variables(&self, frame: &Frame) -> Vec<Variable> {
    let prototype = &self.store.prototypes[frame.prototype];

    let position = frame.position.previous().index();

    let mut locals = prototype
      .variables
      .iter()
      .filter(|local| {
        (local.start.index()..local.end.index()).contains(&position)
      })
      .collect::<Vec<&Local>>();

    locals.sort_by_key(|local| cmp::Reverse(local.slot.index()));

    let captured = prototype.free.iter().enumerate().map(|(index, name)| {
      (
        *name,
        Place::Capture {
          capture: CaptureId::new(index),
          closure: frame.base - 1,
        },
      )
    });

    let mut names = BTreeSet::new();

    let mut variables = locals
      .into_iter()
      .map(|local| (local.name, Place::Root(frame.base + local.slot.index())))
      .chain(captured)
      .filter(|(name, _)| names.insert(name.index()))
      .filter_map(|(name, place)| {
        let value = self.read(place);

        (value != Value::UNDEFINED).then(|| Variable {
          name: self.store.name(name).into(),
          place,
          value: self.store.excerpt(value, true),
        })
      })
      .collect::<Vec<Variable>>();

    variables.sort_by(|a, b| a.name.cmp(&b.name));

    variables
  }
}

#[cfg(all(test, not(miri)))]
mod tests {
  use {super::*, pretty_assertions::assert_eq, std::cell::RefCell};

  struct Operator<F>(RefCell<F>);

  impl<F: FnMut(&mut Scope, Option<(&Error, &[Call])>) -> Restart> Monitor
    for Operator<F>
  {
    fn pause(
      &self,
      scope: &mut Scope,
      error: &Error,
      calls: &[Call],
    ) -> Restart {
      self.0.borrow_mut()(scope, Some((error, calls)))
    }

    fn poll(&self, scope: &mut Scope) {
      self.0.borrow_mut()(scope, None);
    }
  }

  fn run(
    source: &str,
    mut pause: impl FnMut(&mut Scope, &Error, &[Call]) -> Restart + 'static,
  ) -> Result<String, String> {
    let mut vm = Vm::stress();

    vm.attach(Operator(RefCell::new(
      move |scope: &mut Scope, paused: Option<(&Error, &[Call])>| match paused {
        None => Restart::Abort,
        Some((error, calls)) => pause(scope, error, calls),
      },
    )));

    let result = vm.scope(|scope| {
      scope.run("foo", source).map(|value| scope.display(value))
    });

    assert!(vm.frames.is_empty());
    assert_eq!(vm.store.roots, []);

    result.map_err(|error| error.to_string())
  }

  #[test]
  fn abort() {
    let count = Rc::new(Cell::new(0));

    let pauses = count.clone();

    assert_eq!(
      run(
        "(define (f) (+ 1 nil)) (define (g) (f) 1) (g)",
        move |_, _, _| {
          pauses.update(|count| count + 1);
          Restart::Abort
        }
      ),
      Err("foo:1:13: expected number, found nil".into())
    );

    assert_eq!(count.get(), 1);
  }

  #[test]
  fn interrupts() {
    let interrupt = Interrupt::default();

    interrupt.trigger();

    let mut vm = Vm::new();

    vm.scope(|scope| {
      assert_eq!(
        scope
          .interruptible(&interrupt, |scope| {
            scope
              .run("foo", "(try (while true) (catch _ => 1))")
              .map(|_| ())
          })
          .unwrap_err()
          .to_string(),
        "interrupted"
      );
    });

    assert!(!vm.metered);
  }

  #[test]
  fn interrupts_stop_single_steps() {
    let interrupt = Interrupt::default();

    let mut vm = Vm::new();

    vm.scope(|scope| {
      let value = scope
        .run(
          "foo",
          "(let loop (n 20 x [1]) (if (= n 0) x (loop (- n 1) [x x])))",
        )
        .unwrap();

      interrupt.trigger();

      let string = scope.global("string").unwrap();

      assert_eq!(
        scope
          .interruptible(&interrupt, |scope| scope.call(string, &[value]))
          .unwrap_err()
          .to_string(),
        "interrupted"
      );
    });
  }

  #[test]
  fn invalid_restarts() {
    let mut errors = Vec::new();

    assert_eq!(
      run(
        "(define (f x) (+ x nil)) (define (g) (f 1) 1) (g)",
        move |scope, error, calls| {
          errors.push(error.to_string());

          match errors.len() {
            1 => Restart::Retry(2),
            2 => Restart::Retry(3),
            3 => {
              scope.run("bar", "(define (f) 1)").unwrap();
              Restart::Retry(0)
            }
            _ => {
              assert_eq!(calls.len(), 3);

              assert_eq!(
                errors[1..],
                [
                  "only a call to a function can be retried or returned from",
                  "only a call to a function can be retried or returned from",
                  "expected 0 arguments, found 1",
                ]
              );

              Restart::Abort
            }
          }
        }
      ),
      Err("foo:1:15: expected number, found nil".into())
    );
  }

  #[test]
  fn modules() {
    let mut vm = Vm::stress();

    vm.loader(|_| {
      Ok("(define (f) (g)) (define (g) (+ 1 nil)) (export f)".into())
    });

    vm.attach(Operator(RefCell::new(
      |scope: &mut Scope, paused: Option<(&Error, &[Call])>| {
        if let Some((_, [call, ..])) = paused {
          scope
            .evaluate(Context::Call(call), "bar", "(define (g) 2)")
            .unwrap();
        }

        Restart::Retry(0)
      },
    )));

    vm.scope(|scope| {
      let value = scope.run("foo", "(import m) (m.f)").unwrap();

      assert_eq!(scope.extract::<i64>(value).unwrap(), 2);

      scope
        .evaluate(Context::Module("m"), "bar", "(define (f) 3)")
        .unwrap();

      let value = scope.run("foo", "(m.f)").unwrap();

      assert_eq!(scope.extract::<i64>(value).unwrap(), 3);

      assert_eq!(
        scope
          .evaluate(Context::Module("n"), "bar", "1")
          .unwrap_err()
          .to_string(),
        "module `n` was not found"
      );
    });
  }

  #[test]
  fn poll() {
    let mut vm = Vm::new();

    vm.attach(Operator(RefCell::new(
      |scope: &mut Scope, _: Option<(&Error, &[Call])>| {
        scope.run("bar", "(define (f) false)").unwrap();
        Restart::Abort
      },
    )));

    vm.fuel(Some(5000));

    vm.scope(|scope| {
      scope
        .run("foo", "(define (f) true) (while (f))")
        .map(|_| ())
        .unwrap();
    });

    vm.detach();

    assert!(vm.metered);
  }

  #[test]
  fn retry() {
    #[track_caller]
    fn case(source: &str, fix: &'static str, index: usize, expected: &str) {
      assert_eq!(
        run(source, move |scope, _, _| {
          scope.run("bar", fix).unwrap();
          Restart::Retry(index)
        }),
        Ok(expected.into()),
        "{source}"
      );
    }

    case(
      "(define (f x) (+ x nil)) (define (g a) (+ 1 (f a))) (g 2)",
      "(define (f x) (* x 10))",
      0,
      "21",
    );
    case(
      "(define (f x) (+ x nil)) (define (g a) (+ 1 (f a))) (+ 1 (g 2))",
      "(define (g a) a)",
      1,
      "3",
    );
    case(
      "(define y nil) (define (f a & r b: c: 2) [a r b c (+ y 1)]) (f 1 [2] 3 b: 4)",
      "(set! y 5)",
      0,
      "[1 [[2] 3] 4 2 6]",
    );
    case(
      "(define y nil) (map [1 2] (fn (x) (+ x y)))",
      "(set! y 1)",
      0,
      "[2 3]",
    );
    case(
      "(define (f x y: 2) (set! x 3) (define (g) (set! y 4)) (g) (+ x nil)) (f 1)",
      "(define (f x y: 5) [x y])",
      0,
      "[1 5]",
    );
    case(
      "(struct A x) (define (f a) a.y) (f (A 1))",
      "(define f .x)",
      0,
      "1",
    );
  }

  #[test]
  fn returns() {
    assert_eq!(
      run(
        "(define (f x) (+ x nil)) (define (g a) (+ 1 (f a))) (g 2)",
        |scope, _, calls| {
          let value = scope
            .evaluate(Context::Call(&calls[0]), "bar", "(+ x 5)")
            .unwrap();

          Restart::Return(0, scope.root(value))
        }
      ),
      Ok("8".into())
    );
  }

  #[test]
  fn returns_from_other_vms_are_refused() {
    let mut errors = Vec::new();

    run("(define (f) (+ 1 nil)) (f)", move |_, error, _| {
      errors.push(error.to_string());

      if let [_, error] = errors.as_slice() {
        assert_eq!(error, "a value belongs to a different VM");
        return Restart::Abort;
      }

      Vm::new().scope(|scope| {
        let value = scope.value("foo").unwrap();

        Restart::Return(0, scope.root(value))
      })
    })
    .unwrap_err();
  }

  #[test]
  fn unpaused() {
    #[track_caller]
    fn case(source: &str) {
      run(source, |_, _, _| panic!("paused")).ok();
    }

    case("(+ 1 nil)");
    case("(define (f) (+ 1 nil)) (try (f) (catch _ => 1))");
    case("(define (f) (f) 1) (f)");
    case("(define (f) foo)");
  }

  #[test]
  fn variables() {
    #[track_caller]
    fn case(source: &str, expected: &'static [(&'static str, &'static str)]) {
      run(source, move |scope, _, calls| {
        assert_eq!(
          calls[0]
            .variables
            .iter()
            .map(|Variable { name, value, .. }| (name.as_str(), value.as_str()))
            .collect::<Vec<(&str, &str)>>(),
          expected
        );

        for Variable { name, value, .. } in &calls[0].variables {
          let actual = scope
            .evaluate(Context::Call(&calls[0]), "bar", name)
            .unwrap();

          assert_eq!(scope.display(actual), *value);
        }

        Restart::Abort
      })
      .unwrap_err();
    }

    case(
      "(define (f a b: 2) (let (c \"d\") (+ a nil))) (f 1)",
      &[("a", "1"), ("b", "2"), ("c", "\"d\"")],
    );
    case(
      "(define (f a) (let (b 1) b) (let (a 2 c 3) (+ a nil))) (f 1)",
      &[("a", "2"), ("c", "3")],
    );
    case(
      "(define (f a) (define b 1) (set! b 2) (define (g c) (+ b a c nil)) (g 3)) (f 1)",
      &[("a", "1"), ("b", "2"), ("c", "3")],
    );
    case(
      "(define (f [a & b]) (match b [c d] => (+ c nil))) (f [1 2 3])",
      &[("a", "1"), ("b", "[2 3]"), ("c", "2"), ("d", "3")],
    );
    case("(define (f a) (define b (+ a nil)) b) (f 1)", &[("a", "1")]);
    case(
      "(define (f) (for (a [1 2]) (when (= a 2) (+ a nil)))) (f)",
      &[("a", "2")],
    );
  }
}
