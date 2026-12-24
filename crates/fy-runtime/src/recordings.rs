use super::*;

impl Scope<'_, '_> {
  pub fn replay(
    &mut self,
    entries: impl IntoIterator<Item = Entry>,
    target: Option<u64>,
  ) -> Result {
    self.vm.tape = Tape::Play(entries.into_iter().collect());

    self.vm.tracer = Some(Tracer::new(target));

    loop {
      let entry = match &mut self.vm.tape {
        Tape::Off | Tape::Record { .. } => return Ok(()),
        Tape::Play(entries) => entries.pop_front(),
      };

      match entry {
        None => return Ok(()),
        Some(Entry::Function(name)) => {
          self
            .vm
            .raw_function(&name, |_, _| Err(error::Unavailable.build()))?;
        }
        Some(Entry::Run { name, source }) => {
          self.scope(|scope| scope.run(&name, &source).map(|_| ()))?;
        }
        Some(
          Entry::Fail(_)
          | Entry::Input(_)
          | Entry::Module { .. }
          | Entry::Return(_),
        ) => return Err(error::Diverged.build()),
      }
    }
  }
}

impl<'scope> Scope<'scope, '_> {
  pub(crate) fn host(
    &mut self,
    f: impl FnOnce(&mut Self) -> Result<Handle<'scope>>,
  ) -> Result<Handle<'scope>> {
    match self.vm.tape.play().transpose()? {
      None => {}
      Some(Entry::Fail(message)) => {
        return Err(error::Host { message }.build());
      }
      Some(Entry::Return(value)) => {
        let literal = value.literal(self.vm);
        let value = self.vm.literal(&literal);
        return Ok(self.push(value));
      }
      Some(
        Entry::Function(_)
        | Entry::Input(_)
        | Entry::Module { .. }
        | Entry::Run { .. },
      ) => return Err(error::Diverged.build()),
    }

    self.vm.enter_host(true);

    let result = f(self);

    self.vm.enter_host(false);

    if !matches!(self.vm.tape, Tape::Record { .. }) {
      return result;
    }

    let entry = match &result {
      Err(error) if error.is_fatal() => return result,
      Err(error) => Entry::Fail(error.to_string()),
      Ok(value) => Entry::Return(Plain::new(self.vm, self.resolve(*value))?),
    };

    self.vm.tape.record(|| entry)?;

    result
  }
}

impl Vm {
  fn enter_host(&mut self, value: bool) {
    if let Tape::Record { inside, .. } = &mut self.tape {
      *inside = value;
    }
  }

  pub(crate) fn load(&mut self, module: &str) -> Result<String> {
    let undefined = || error::UndefinedModule { module }.build();

    match self.tape.play().transpose()? {
      None => {}
      Some(Entry::Module { name, source }) if name == module => {
        return source.ok_or_else(undefined);
      }
      Some(_) => return Err(error::Diverged.build()),
    }

    let result = self.loader.clone().ok_or_else(undefined)?(module);

    self.tape.record(|| Entry::Module {
      name: module.into(),
      source: result.as_ref().ok().cloned(),
    })?;

    result
  }

  pub(crate) fn read_line(&mut self) -> Result<Option<String>> {
    match self.tape.play().transpose()? {
      None => {}
      Some(Entry::Input(line)) => return Ok(line),
      Some(_) => return Err(error::Diverged.build()),
    }

    let mut line = String::new();

    let count = self.input.read_line(&mut line).context(error::Input)?;

    let line = (count > 0).then(|| {
      let line = line.strip_suffix('\n').unwrap_or(&line);

      line.strip_suffix('\r').unwrap_or(line).to_string()
    });

    self.tape.record(|| Entry::Input(line.clone()))?;

    Ok(line)
  }

  pub fn record(
    &mut self,
    recorder: impl FnMut(Entry) -> io::Result<()> + 'static,
  ) -> Result {
    self.tape = Tape::Record {
      inside: false,
      recorder: Box::new(recorder),
    };

    let names = self.recorded_functions();

    for name in names {
      self.tape.record(|| Entry::Function(name))?;
    }

    Ok(())
  }

  fn recorded_functions(&self) -> Vec<String> {
    self
      .host
      .iter()
      .filter(|(_, index)| {
        matches!(self.globals[**index].unpack(), Unpacked::Function(_))
      })
      .map(|(name, _)| name.clone())
      .collect()
  }

  pub fn steps(&self) -> u64 {
    self.tracer.as_ref().map_or(0, |tracer| tracer.steps)
  }
}

#[cfg(all(test, not(miri)))]
mod tests {
  use {super::*, pretty_assertions::assert_eq, std::cell::RefCell};

  #[derive(Clone, Default)]
  struct Output(Rc<RefCell<Vec<u8>>>);

  impl Write for Output {
    fn flush(&mut self) -> io::Result<()> {
      Ok(())
    }

    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
      self.0.borrow_mut().write(buffer)
    }
  }

  struct Watcher(Rc<RefCell<Vec<String>>>);

  impl Monitor for Watcher {
    fn pause(&self, _: &mut Scope, _: &Error, _: &[Call]) -> Restart {
      Restart::Abort
    }

    fn poll(&self, _: &mut Scope) {}

    fn stop(&self, scope: &mut Scope, calls: &[Call]) {
      let Call {
        name,
        position: (line, _),
        variables,
        ..
      } = &calls[0];

      let variables = variables
        .iter()
        .map(|Variable { name, value, .. }| format!("{name}={value}"))
        .collect::<Vec<String>>()
        .join(" ");

      scope
        .evaluate(Context::Call(&calls[0]), "bar", "(define x 5)")
        .unwrap();

      self
        .0
        .borrow_mut()
        .push(format!("{name}:{line} {variables}"));
    }
  }

  fn record(
    source: &str,
    configure: impl FnOnce(&mut Vm),
  ) -> (Vec<Entry>, Result<String, String>) {
    let mut vm = Vm::stress();

    configure(&mut vm);

    let entries = Rc::new(RefCell::new(Vec::new()));

    let recorded = entries.clone();

    vm.record(move |entry| {
      recorded.borrow_mut().push(entry);
      Ok(())
    })
    .unwrap();

    let result = vm.scope(|scope| {
      scope
        .run("foo", source)
        .map(|value| scope.display(value))
        .map_err(|error| error.to_string())
    });

    (entries.take(), result)
  }

  fn replay(
    entries: &[Entry],
    target: Option<u64>,
  ) -> (Result<(), String>, u64, Vec<String>) {
    let mut vm = Vm::stress();

    let stops = Rc::new(RefCell::new(Vec::new()));

    vm.attach(Watcher(stops.clone()));

    let result = vm
      .scope(|scope| scope.replay(entries.iter().cloned(), target))
      .map_err(|error| error.to_string());

    (result, vm.steps(), stops.take())
  }

  #[test]
  fn divergence() {
    #[track_caller]
    fn case(entries: &[Entry], expected: &str) {
      let run = |source: &str| Entry::Run {
        name: "foo".into(),
        source: source.into(),
      };

      let entries = iter::once(Entry::Function("f".into()))
        .chain([run("(f)")])
        .chain(entries.iter().cloned())
        .collect::<Vec<Entry>>();

      assert_eq!(replay(&entries, None).0, Err(expected.into()));
    }

    case(&[], "the recording ends here");
    case(
      &[Entry::Input(None)],
      "the program doesn't match its recording",
    );
    case(
      &[Entry::Return(Plain::Nil), Entry::Return(Plain::Nil)],
      "the program doesn't match its recording",
    );
  }

  #[test]
  fn recordings() {
    let source = "(import m)
      (define (g x) (f x))
      (print (read-line) (read-line))
      (print (try (h) (catch e => e.message)))
      (print (g 1) (m.d))";

    let output = Output::default();

    let (entries, result) = record(source, |vm| {
      vm.output(output.clone());

      vm.input(io::Cursor::new("foo\r\n"));

      vm.loader(|_| Ok("(define (d) (f nil)) (export d)".into()));

      vm.raw_function("f", |scope, _| {
        let literal = Literal::List(vec![
          Literal::Map(vec![(
            Literal::String("a".into()),
            Literal::Float(f64::NAN),
          )]),
          Literal::Symbol(scope.vm.intern("b")),
          Literal::Boolean(true),
          Literal::Integer(i64::MAX),
          Literal::List(Vec::new()),
        ]);

        let value = scope.vm.literal(&literal);

        Ok(scope.push(value))
      })
      .unwrap();

      vm.function("h", || Err::<(), &str>("bar")).unwrap();
    });

    assert_eq!(result, Ok("nil".into()));

    let mut vm = Vm::stress();

    let replayed = Output::default();

    vm.output(replayed.clone());

    vm.scope(|scope| scope.replay(entries, None)).unwrap();

    let [output, replayed] = [output, replayed]
      .map(|output| String::from_utf8(output.0.take()).unwrap());

    assert_eq!(output.lines().count(), 3);
    assert_eq!(replayed, output);
  }

  #[test]
  fn stops() {
    #[track_caller]
    fn case(source: &str, expected: &[&str]) {
      let (entries, _) = record(source, |_| {});

      let (_, steps, _) = replay(&entries, None);

      let actual = (1..=steps)
        .flat_map(|step| {
          let (result, _, lines) = replay(&entries, Some(step));

          assert_eq!(result, Err("interrupted".into()));

          lines
        })
        .collect::<Vec<String>>();

      assert_eq!(actual, expected, "{source}");
    }

    case("(print 1)\n\n(print 2)", &["foo:1 ", "foo:3 "]);
    case(
      "(define (f x)\n(+ x 1))\n(f 1)\n(f 2)",
      &[
        "foo:1 ",
        "foo:3 ",
        "foo:2 x=1",
        "foo:3 ",
        "foo:4 ",
        "foo:2 x=2",
      ],
    );
    case(
      "(define (f x)\n(if (= x 0) 1 (f (- x 1))))\n(f 2)",
      &["foo:1 ", "foo:3 ", "foo:2 x=2", "foo:2 x=1", "foo:2 x=0"],
    );
    case(
      "(define (f x)\n(let (y 2)\n(+ y nil)))\n(f 1)",
      &["foo:1 ", "foo:4 ", "foo:2 x=1", "foo:3 x=1 y=2"],
    );
  }

  #[test]
  fn unrecordable() {
    #[track_caller]
    fn case(
      f: impl for<'scope, 'env> Fn(
        &mut Scope<'scope, 'env>,
        &[Handle<'scope>],
      ) -> Result<Handle<'scope>>
      + 'static,
      expected: &str,
    ) {
      let (_, result) = record("(f)", |vm| vm.raw_function("f", f).unwrap());

      assert_eq!(result, Err(expected.into()));
    }

    case(
      |scope, _| scope.global("print"),
      "a function can't be recorded",
    );
    case(
      |scope, _| scope.run("bar", "1"),
      "a host function that runs code can't be recorded",
    );
  }
}
