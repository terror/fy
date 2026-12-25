use super::*;

impl Scope<'_, '_> {
  pub fn replay(
    &mut self,
    entries: impl IntoIterator<Item = Entry>,
    target: Option<u64>,
  ) -> Result {
    self.vm.tape = Tape::Play(entries.into_iter().collect());

    self.vm.tracer = Some(Tracer::new(target));

    let mut result = Ok(());

    while let Tape::Play(entries) = &mut self.vm.tape
      && let Some(entry) = entries.pop_front()
    {
      result = self.play(entry);

      if let Err(
        Error::Diverged { .. }
        | Error::Interrupted { .. }
        | Error::RecordingEnd { .. },
      ) = result
      {
        break;
      }
    }

    result
  }
}

impl<'scope> Scope<'scope, '_> {
  pub(crate) fn host(
    &mut self,
    f: impl FnOnce(&mut Self) -> Result<Handle<'scope>>,
  ) -> Result<Handle<'scope>> {
    if self.vm.depth == 0 || self.vm.tape.is_inside() {
      return f(self);
    }

    if let Some(entry) = self.vm.tape.play().transpose()? {
      return self.play_host(entry);
    }

    if matches!(self.vm.tape, Tape::Record(_)) {
      self.record(f)
    } else {
      f(self)
    }
  }

  fn play(&mut self, entry: Entry) -> Result {
    match entry {
      Entry::Call {
        arguments,
        module,
        name,
      } => {
        let function = self
          .vm
          .exported(module.as_deref(), &name)
          .context(error::Diverged)?;

        self.scope(|scope| {
          let function = scope.push(function);

          let arguments = arguments
            .iter()
            .map(|argument| {
              let value = argument.value(scope.vm)?;

              Ok(scope.push(value))
            })
            .collect::<Result<Vec<Handle>>>()?;

          scope.call(function, &arguments).map(|_| ())
        })
      }
      Entry::Function(name) => self
        .vm
        .raw_function(&name, |_, _| Err(error::Unavailable.build())),
      Entry::Limits { fuel, memory } => {
        self.vm.fuel(fuel);
        self.vm.memory(memory);
        Ok(())
      }
      Entry::Loans(loans) => self.vm.replay_loans(loans),
      Entry::Run {
        module,
        name,
        source,
      } => self.scope(|scope| {
        scope
          .evaluate(
            module.as_deref().map_or(Context::Main, Context::Module),
            &name,
            &source,
          )
          .map(|_| ())
      }),
      Entry::Type { members, name } => {
        self.vm.replay_type(members, name);
        Ok(())
      }
      Entry::Fail(_)
      | Entry::Input(_)
      | Entry::Module { .. }
      | Entry::Raise(_)
      | Entry::Return(_) => Err(error::Diverged.build()),
    }
  }

  fn play_host(&mut self, entry: Entry) -> Result<Handle<'scope>> {
    match entry {
      Entry::Fail(message) => Err(error::Host { message }.build()),
      Entry::Raise(value) => {
        let value = value.value(self.vm)?;

        Err(self.vm.raised(value))
      }
      Entry::Return(value) => {
        let value = value.value(self.vm)?;

        Ok(self.push(value))
      }
      Entry::Call { .. }
      | Entry::Function(_)
      | Entry::Input(_)
      | Entry::Limits { .. }
      | Entry::Loans(_)
      | Entry::Module { .. }
      | Entry::Run { .. }
      | Entry::Type { .. } => Err(error::Diverged.build()),
    }
  }

  fn record(
    &mut self,
    f: impl FnOnce(&mut Self) -> Result<Handle<'scope>>,
  ) -> Result<Handle<'scope>> {
    let state = (Cell::new(None), true, Cell::new(0));

    let guard = Guard::new(self, state, |scope, (fuel, inside, work)| {
      mem::swap(&mut scope.vm.fuel, fuel);
      mem::swap(&mut scope.vm.work, work);

      if let Tape::Record(recorder) = &mut scope.vm.tape {
        mem::swap(&mut recorder.inside, inside);
      }
    });

    let result = f(guard.target);

    drop(guard);

    let result = result.map_err(|error| self.vm.adopt(error));

    let entry = match &result {
      Err(error) if error.is_fatal() => return result,
      Err(Error::Raised { value, .. })
        if let value = self.vm.unroot(value)?
          && !self.vm.is_instance(value, Vm::ERROR) =>
      {
        Entry::Raise(Plain::new(self.vm, value)?)
      }
      Err(error) => Entry::Fail(error.to_string()),
      Ok(value) => Entry::Return(Plain::new(self.vm, self.resolve(*value))?),
    };

    self.vm.tape.record(|| entry)?;

    result
  }
}

impl Vm {
  pub(crate) fn call_entry(
    &self,
    function: Value,
    arguments: &[Value],
  ) -> Result<Option<Entry>> {
    match function.unpack() {
      Unpacked::Accessor(_) => return Ok(None),
      Unpacked::Function(_)
        if self
          .host
          .values()
          .any(|index| self.globals[*index] == function) =>
      {
        return Ok(None);
      }
      _ => {}
    }

    let (module, name) =
      self.exporter(function).context(error::Unrecordable {
        what: "a call to a function without a name",
      })?;

    Ok(Some(Entry::Call {
      arguments: arguments
        .iter()
        .map(|argument| Plain::new(self, *argument))
        .collect::<Result<Vec<Plain>>>()?,
      module,
      name,
    }))
  }

  fn exported(&self, module: Option<&str>, name: &str) -> Option<Value> {
    let bindings = match module {
      None => &self.main.bindings,
      Some(module) => &self.namespace(module)?.bindings,
    };

    match bindings
      .get(&name.into())
      .or_else(|| self.builtins.get(name))?
    {
      Binding::Global { index, .. } => Some(self.globals[*index]),
      Binding::Host | Binding::Macro(_) | Binding::Module(_) => None,
      Binding::Structure(index) => Some(Value::structure(*index)),
    }
  }

  fn exporter(&self, function: Value) -> Option<(Option<String>, String)> {
    let modules =
      self
        .modules
        .iter()
        .filter_map(|(module, state)| match state {
          ModuleState::Loaded(namespace) => {
            Some((Some(module.clone()), namespace))
          }
          ModuleState::Loading => None,
        });

    iter::once((None, &self.main))
      .chain(modules)
      .flat_map(|(module, namespace)| {
        namespace
          .bindings
          .keys()
          .map(move |name| (module.clone(), name.text.clone()))
      })
      .chain(self.builtins.keys().map(|name| (None, name.clone())))
      .find(|(module, name)| {
        self.exported(module.as_deref(), name) == Some(function)
      })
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

    if !self.tape.is_inside() {
      self.tape.record(|| Entry::Input(line.clone()))?;
    }

    Ok(line)
  }

  pub fn record(
    &mut self,
    recorder: impl FnMut(Entry) -> io::Result<()> + 'static,
  ) -> Result {
    self.tape = Tape::Record(Recorder::new(recorder));

    for class in &self.classes {
      self.tape.record(|| class.entry())?;
    }

    let functions = self.host.iter().filter(|(_, index)| {
      matches!(self.globals[**index].unpack(), Unpacked::Function(_))
    });

    for (name, _) in functions {
      self.tape.record(|| Entry::Function(name.clone()))?;
    }

    Ok(())
  }

  pub(crate) fn record_host(
    &mut self,
    f: impl FnOnce(&Self) -> Result<Option<Entry>>,
  ) -> Result {
    if self.depth > 0
      || self.tape.is_inside()
      || !matches!(self.tape, Tape::Record(_))
    {
      return Ok(());
    }

    let Some(entry) = f(self)? else {
      return Ok(());
    };

    let loans = self
      .loans
      .iter()
      .map(|loan| (self.name(loan.name).into(), loan.class.index()))
      .collect();

    let memory = self.memory.checked_mul(size_of::<u64>());

    let Tape::Record(recorder) = &mut self.tape else {
      return Ok(());
    };

    recorder.limits(self.fuel.get(), memory)?;
    recorder.loans(loans)?;
    recorder.record(entry)
  }

  fn replay_loans(&mut self, loans: Vec<(String, usize)>) -> Result {
    self.loans.clear();

    for (name, class) in loans {
      self.slot(&name)?;

      let name = self.intern(&name);

      self.loans.push(Loan {
        class: ClassId::new(class),
        name,
        value: None,
      });
    }

    Ok(())
  }

  fn replay_type(&mut self, members: Vec<(String, Shape)>, name: String) {
    let native = || Native::new(|_, _| Err(error::Unavailable.build()));

    let members = members
      .into_iter()
      .map(|(name, shape)| {
        let member = match shape {
          Shape::Field => Member::Field {
            get: native(),
            set: native(),
          },
          Shape::Method => Member::Method(native()),
          Shape::Object(class) => Member::Object {
            class: ClassId::new(class),
            projection: Projection::new(|value| value),
          },
        };

        (name, member)
      })
      .collect();

    self.classes.push(Rc::new(Class {
      members,
      name,
      type_id: None,
    }));
  }

  pub(crate) fn slot(&mut self, name: &str) -> Result<Value> {
    let index = self.intern(name);

    let slot = Value::slot(index);

    ensure! {
      self.loans.iter().all(|loan| loan.name != index),
      error::AlreadyLent { name },
    }

    if self.host.get(name).map(|index| self.globals[*index]) != Some(slot) {
      self.define(name, slot)?;
    }

    Ok(slot)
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

    vm.output(io::sink());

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

    vm.output(io::sink());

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
        module: None,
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
  fn hosts() {
    let mut vm = Vm::stress();

    vm.raw_function("f", |scope, _| {
      let read = scope.global("read-line")?;

      scope.call(read, &[])
    })
    .unwrap();

    vm.raw_function("g", |scope, _| {
      let raise = scope.global("raise")?;

      let value = scope.value(vec![1])?;

      scope.call(raise, &[value])
    })
    .unwrap();

    vm.input(io::Cursor::new("foo"));

    let output = Output::default();

    vm.output(output.clone());

    let entries = Rc::new(RefCell::new(Vec::new()));

    let recorded = entries.clone();

    vm.record(move |entry| {
      recorded.borrow_mut().push(entry);
      Ok(())
    })
    .unwrap();

    vm.scope(|scope| {
      scope
        .run(
          "foo",
          "(struct Foo a: (print (f)) b: (print (try (g) (catch e => e))))",
        )
        .unwrap();

      let function = scope.global("Foo").unwrap();

      scope.call(function, &[]).unwrap();
    });

    let mut vm = Vm::stress();

    let replayed = Output::default();

    vm.output(replayed.clone());

    vm.scope(|scope| scope.replay(entries.take(), None))
      .unwrap();

    for output in [output, replayed] {
      assert_eq!(String::from_utf8(output.0.take()).unwrap(), "foo\n[1]\n");
    }
  }

  #[test]
  fn loans() {
    struct Foo {
      bar: Bar,
      count: i64,
    }

    struct Bar {
      title: String,
    }

    let mut vm = Vm::stress();

    vm.function("g", || 5).unwrap();

    vm.register(
      HostType::<Bar>::new("Bar").field("title", |bar| &mut bar.title),
    )
    .unwrap();

    let entries = Rc::new(RefCell::new(Vec::new()));

    let recorded = entries.clone();

    vm.record(move |entry| {
      recorded.borrow_mut().push(entry);
      Ok(())
    })
    .unwrap();

    vm.register(
      HostType::<Foo>::new("Foo")
        .field("count", |foo| &mut foo.count)
        .method("add", |foo: &mut Foo, n: i64| {
          foo.count += n;
          foo.count
        })
        .object("bar", |foo| &mut foo.bar)
        .raw_method("nested", |_, scope, _| {
          let function = scope.global("g")?;
          scope.call(function, &[])
        })
        .raw_method("title", |_, scope, _| scope.global("bar")),
    )
    .unwrap();

    vm.loader(|_| {
      Ok(
        "(define (tick foo) (set! foo.count 0) foo.count) (export tick)".into(),
      )
    });

    let output = Output::default();

    vm.output(output.clone());

    let (mut foo, mut bar) = (
      Foo {
        bar: Bar {
          title: "foo".into(),
        },
        count: 1,
      },
      Bar {
        title: "bar".into(),
      },
    );

    let tick = vm.scope(|scope| {
      let tick = scope
        .run(
          "foo",
          "(import host/foo)
           (import m)
           (define (update n)
             (print foo.count (foo.add n) foo.count (foo.nested))
             (set! foo.bar.title \"{foo.bar.title}!\")
             (print foo.bar.title foo.bar (.count foo))
             (let (bar (foo.title)) (print bar.title))
             (print (try (foo.add nil) (catch e => e.message)))
             (print (try foo.baz (catch e => e.message))))
           (define (spin) (while true))
           m.tick",
        )
        .unwrap();

      scope.root(tick)
    });

    vm.scope(|scope| {
      let update = scope.global("update").unwrap();

      let one = scope.value(1).unwrap();

      scope.call(update, &[one]).map(|_| ()).unwrap_err();

      scope.lend("foo", &mut foo).unwrap();

      let handle = scope.lend("bar", &mut bar).unwrap();

      scope.get(handle, "title").unwrap();

      scope.call(update, &[one]).unwrap();

      let g = scope.global("g").unwrap();

      scope.call(g, &[]).unwrap();

      let print = scope.global("print").unwrap();

      scope.call(print, &[handle]).unwrap();
    });

    vm.scope(|scope| {
      let foo = scope.lend("foo", &mut foo).unwrap();

      let tick = scope.handle(&tick);

      scope.call(tick, &[foo]).unwrap();
    });

    vm.fuel(Some(10));
    vm.memory(Some(1 << 20));

    vm.scope(|scope| {
      let spin = scope.global("spin").unwrap();

      assert_eq!(
        scope.call(spin, &[]).unwrap_err().to_string(),
        "out of fuel"
      );
    });

    vm.fuel(None);

    vm.scope(|scope| {
      scope
        .evaluate(Context::Module("m"), "bar", "(print (tick 1))")
        .map(|_| ())
        .unwrap_err();

      scope.run("bar", "(print 2)").unwrap();

      let function = scope.run("bar", "(fn () 1)").unwrap();

      assert_eq!(
        scope.call(function, &[]).unwrap_err().to_string(),
        "a call to a function without a name can't be recorded"
      );
    });

    let mut vm = Vm::stress();

    let replayed = Output::default();

    vm.output(replayed.clone());

    vm.scope(|scope| scope.replay(entries.take(), None))
      .unwrap();

    let [output, replayed] = [output, replayed]
      .map(|output| String::from_utf8(output.0.take()).unwrap());

    assert_eq!(replayed, output);

    assert_eq!(
      output,
      "1 2 2 5
foo! foo.bar 2
bar
expected integer, found nil
`Foo` has no field or method `baz`
bar
2
"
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
