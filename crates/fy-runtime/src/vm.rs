use super::*;

pub struct Vm {
  pub(crate) aborted: bool,
  pub(crate) builtins: BTreeMap<String, Binding>,
  pub(crate) busy: bool,
  pub(crate) caught: Option<(Root, Error)>,
  pub(crate) classes: Table<ClassId, Rc<Class>>,
  pub(crate) definitions: BTreeMap<GlobalId, (Rc<Script>, Definition)>,
  pub(crate) depth: usize,
  pub(crate) frames: Vec<Frame>,
  pub(crate) global_names: Table<GlobalId, NameId>,
  pub(crate) handlers: Vec<Handler>,
  pub(crate) host: BTreeMap<String, GlobalId>,
  pub(crate) input: Box<dyn BufRead>,
  pub(crate) loader: Option<Loader>,
  pub(crate) loans: Vec<Loan>,
  pub(crate) main: Namespace,
  pub(crate) metered: bool,
  pub(crate) modules: BTreeMap<String, ModuleState>,
  pub(crate) monitor: Option<Rc<dyn Monitor>>,
  pub(crate) origins: Vec<Origin>,
  pub(crate) output: Box<dyn Write>,
  pub(crate) store: Store,
  pub(crate) tape: Tape,
  pub(crate) ticks: u64,
  #[cfg(feature = "jit")]
  pub(crate) tier: Tier,
  pub(crate) tracer: Option<Tracer>,
}

impl Default for Vm {
  fn default() -> Self {
    Self::new()
  }
}

impl Vm {
  pub(crate) const ERROR: StructureId = StructureId::FIRST;

  pub fn attach(&mut self, monitor: impl Monitor + 'static) {
    self.store.inputs = Inputs::default();
    self.monitor = Some(Rc::new(monitor));
    self.meter();
  }

  pub(crate) fn checkpoint(&mut self) -> Result {
    self.store.meter.check_interrupt()?;

    self.poll();

    Ok(())
  }

  pub(crate) fn class(&self, id: TypeId) -> Option<ClassId> {
    self.classes.position(|class| class.type_id == Some(id))
  }

  pub(crate) fn compile(
    &mut self,
    name: &str,
    source: &str,
    namespace: Namespace,
    origin: Origin,
    locals: &[String],
  ) -> Result<Program> {
    let module = fy_syntax::parse(name, source)
      .map_err(|diagnostics| error::Syntax { diagnostics }.build())?;

    let script = Rc::new(Script {
      name: name.into(),
      origin,
      text: source.into(),
    });

    self.compile_module(&script, &module, namespace, locals)
  }

  pub(crate) fn compile_module(
    &mut self,
    script: &Rc<Script>,
    module: &Module,
    namespace: Namespace,
    locals: &[String],
  ) -> Result<Program> {
    fy_compiler::compile(script, module, namespace, locals, self).map_err(
      |failure| match failure {
        Failure::Compile(errors) => error::Syntax {
          diagnostics: errors
            .into_iter()
            .map(|error| {
              Diagnostic::new(
                &script.name,
                &script.text,
                error.span,
                &error.kind,
              )
              .notes(error.notes())
            })
            .collect::<Vec<Diagnostic>>(),
        }
        .build(),
        Failure::Import(_, error)
          if error.is_fatal() || !error.diagnostics().is_empty() =>
        {
          error
        }
        Failure::Import(span, error) => error::Syntax {
          diagnostics: vec![Diagnostic::new(
            &script.name,
            &script.text,
            span,
            error,
          )],
        }
        .build(),
      },
    )
  }

  pub(crate) fn define(&mut self, name: &str, value: Value) -> Result {
    ensure! {
      !self.host.contains_key(name),
      error::DuplicateName { name },
    }

    let index = self.global(name);

    self.store.globals[index] = value;

    self.host.insert(name.into(), index);

    Ok(())
  }

  pub fn detach(&mut self) {
    self.store.inputs = Inputs::default();
    self.monitor = None;
    self.meter();
  }

  pub fn fuel(&mut self, fuel: Option<u64>) {
    self.store.meter.fuel.set(fuel);
    self.meter();
  }

  pub fn function<Signature>(
    &mut self,
    name: &str,
    function: impl Function<Signature>,
  ) -> Result {
    self.raw_function(name, move |scope, arguments| {
      function.call(scope, arguments)
    })
  }

  pub fn input(&mut self, input: impl BufRead + 'static) {
    self.input = Box::new(input);
  }

  pub(crate) fn load_prelude(&mut self) {
    if !self.store.structures.is_empty() {
      return;
    }

    let state = (Cell::new(None), BTreeMap::new(), usize::MAX, false);

    let guard = Guard::new(self, state, |vm, (fuel, host, memory, metered)| {
      mem::swap(&mut vm.store.meter.fuel, fuel);
      mem::swap(&mut vm.host, host);
      mem::swap(&mut vm.store.memory, memory);
      mem::swap(&mut vm.metered, metered);
    });

    let vm = &mut *guard.target;

    let Program {
      namespace,
      prototype,
      ..
    } = vm
      .compile(
        "prelude.fy",
        include_str!("prelude.fy"),
        Namespace::default(),
        Origin::Prelude,
        &[],
      )
      .unwrap();

    vm.execute(prototype, &[]).unwrap();

    vm.store.roots.pop();

    vm.builtins.extend(namespace.bindings.into_iter().map(
      |(name, binding)| {
        let binding = match binding {
          Binding::Global { index, .. } => Binding::Global {
            assignable: false,
            index,
          },
          binding => binding,
        };

        (name.text, binding)
      },
    ));

    vm.builtins.remove("sort-items");
  }

  pub fn loader(&mut self, loader: impl Fn(&str) -> Result<String> + 'static) {
    self.loader = Some(Rc::new(loader));
  }

  pub fn memory(&mut self, bytes: Option<usize>) {
    self.store.memory =
      bytes.map_or(usize::MAX, |bytes| bytes / size_of::<u64>());
    self.store.heap.limit(self.store.memory);
  }

  pub(crate) fn meter(&mut self) {
    self.metered = self.store.meter.fuel.get().is_some()
      || self.store.meter.interrupt.is_some()
      || self.monitor.is_some();
  }

  pub fn new() -> Self {
    Self::with_config(Config::default())
  }

  pub fn output(&mut self, output: impl Write + 'static) {
    self.output = Box::new(output);
  }

  pub fn poll(&mut self) {
    if !self.busy {
      self.monitored(|monitor, scope| monitor.poll(scope));
    }
  }

  pub fn raw_function(
    &mut self,
    name: &str,
    function: impl for<'scope, 'env> Fn(
      &mut Scope<'scope, 'env>,
      &[Handle<'scope>],
    ) -> Result<Handle<'scope>>
    + 'static,
  ) -> Result {
    self.define(name, Value::function(self.store.functions.next()))?;

    self.store.functions.push((
      name.into(),
      Native::new(move |scope, arguments| {
        scope.host(|scope| function(scope, arguments))
      }),
    ));

    self.tape.record(|| Entry::Function(name.into()))
  }

  pub fn register<T: 'static>(&mut self, host_type: HostType<T>) -> Result {
    let HostType { members, name, .. } = host_type;

    let id = TypeId::of::<T>();

    ensure! {
      self.class(id).is_none(),
      error::DuplicateType { name },
    }

    let mut class = Class {
      members: BTreeMap::new(),
      name,
      type_id: Some(id),
    };

    for (name, member) in members {
      let member = member.resolve(|(type_id, type_name)| {
        if type_id == id {
          Ok(self.classes.next())
        } else {
          self
            .class(type_id)
            .context(error::UnregisteredType { name: type_name })
        }
      })?;

      ensure! {
        !class.members.contains_key(&name),
        error::DuplicateMember { class: class.name, name },
      }

      class.members.insert(name, member);
    }

    self.tape.record(|| class.entry())?;

    self.classes.push(Rc::new(class));

    Ok(())
  }

  pub fn scope<'env, T>(
    &mut self,
    f: impl for<'scope> FnOnce(&mut Scope<'scope, 'env>) -> T,
  ) -> T {
    f(&mut Scope {
      environment: PhantomData,
      loans: self.loans.len(),
      roots: self.store.roots.len(),
      vm: self,
    })
  }

  #[cfg(test)]
  pub(crate) fn stress() -> Self {
    Self::with_config(Config {
      stress: true,
      ..Config::default()
    })
  }

  pub fn with_config(config: Config) -> Self {
    #[cfg_attr(not(feature = "jit"), expect(unused_variables))]
    let Config {
      nursery,
      stress,
      threshold,
    } = config;

    let mut vm = Self {
      aborted: false,
      builtins: BTreeMap::new(),
      busy: false,
      caught: None,
      classes: Table::default(),
      definitions: BTreeMap::new(),
      depth: 0,
      frames: Vec::new(),
      global_names: Table::default(),
      handlers: Vec::new(),
      host: BTreeMap::new(),
      input: Box::new(io::empty()),
      loader: None,
      loans: Vec::new(),
      main: Namespace::default(),
      metered: false,
      modules: BTreeMap::new(),
      monitor: None,
      origins: Vec::new(),
      output: Box::new(io::stdout()),
      store: Store::new(stress, nursery),
      tape: Tape::Off,
      ticks: 0,
      #[cfg(feature = "jit")]
      tier: Tier::new(threshold),
      tracer: None,
    };

    vm.load_builtins();

    vm
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[cfg_attr(miri, ignore)]
  #[test]
  fn errors_from_other_vms() {
    let mut vm = Vm::stress();

    vm.function("foo", || {
      Vm::stress().scope(|scope| scope.run("bar", "(raise [1])").map(|_| ()))
    })
    .unwrap();

    vm.scope(|scope| {
      let value = scope.run("baz", "(try (foo) (catch e => e))").unwrap();

      assert_eq!(scope.display(value), "(Error \"bar:1:1: uncaught [1]\")");
    });
  }

  #[test]
  fn functions() {
    let mut vm = Vm::stress();

    vm.function("answer", || 42).unwrap();
    vm.function("join", |a: String, b: String| a + &b).unwrap();
    vm.function("parse", |s: String| s.parse::<i64>()).unwrap();

    vm.raw_function("apply", |scope, arguments| {
      let [function, argument] = crate::arguments(arguments)?;

      scope.call(function, &[argument])
    })
    .unwrap();

    vm.scope(|scope| {
      let answer = scope.global("answer").unwrap();
      let join = scope.global("join").unwrap();
      let parse = scope.global("parse").unwrap();
      let apply = scope.global("apply").unwrap();

      let foo = scope.value("foo").unwrap();
      let bar = scope.value("bar").unwrap();
      let number = scope.value("42").unwrap();

      let result = scope.call(answer, &[]).unwrap();
      assert_eq!(scope.extract::<i64>(result).unwrap(), 42);

      let result = scope.call(join, &[foo, bar]).unwrap();
      assert_eq!(scope.extract::<String>(result).unwrap(), "foobar");

      let result = scope.call(apply, &[parse, number]).unwrap();
      assert_eq!(scope.extract::<i64>(result).unwrap(), 42);

      assert_eq!(
        scope.call(apply, &[parse, foo]).unwrap_err().to_string(),
        "invalid digit found in string"
      );

      assert_eq!(
        scope.call(apply, &[join, foo]).unwrap_err().to_string(),
        "expected 2 arguments, found 1"
      );

      assert_eq!(
        scope.call(foo, &[]).unwrap_err().to_string(),
        "expected function, found string"
      );
    });
  }

  #[cfg_attr(miri, ignore)]
  #[test]
  fn hosts_do_not_change_the_prelude() {
    let mut vm = Vm::stress();

    vm.function("reverse", || 1).unwrap();

    vm.scope(|scope| {
      let value = scope.run("foo", "[(map [1 2] -) (reverse)]").unwrap();

      assert_eq!(scope.display(value), "[[-1 -2] 1]");
    });
  }

  #[cfg_attr(miri, ignore)]
  #[test]
  fn limits_do_not_apply_to_the_prelude() {
    #[track_caller]
    fn case(configure: impl FnOnce(&mut Vm), expected: &str) {
      let mut vm = Vm::new();

      configure(&mut vm);

      vm.scope(|scope| {
        assert_eq!(
          scope.run("foo", "(string 1)").unwrap_err().to_string(),
          expected
        );
      });
    }

    case(|vm| vm.fuel(Some(0)), "out of fuel");
    case(|vm| vm.memory(Some(0)), "out of memory");
  }

  #[test]
  fn names() {
    let mut vm = Vm::stress();

    vm.function("foo", || ()).unwrap();

    assert_eq!(
      vm.function("foo", || ()).unwrap_err().to_string(),
      "`foo` is already defined"
    );

    vm.scope(|scope| {
      assert_eq!(
        scope.global("bar").unwrap_err().to_string(),
        "`bar` is not defined"
      );
    });
  }
}
