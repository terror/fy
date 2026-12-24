use super::*;

pub struct Vm {
  pub(crate) builtins: BTreeMap<String, Binding>,
  pub(crate) caught: Option<(Root, Error)>,
  pub(crate) classes: BTreeMap<TypeId, Rc<Class>>,
  pub(crate) constants: Vec<Value>,
  pub(crate) depth: usize,
  pub(crate) frames: Vec<Frame>,
  pub(crate) fuel: Option<u64>,
  pub(crate) functions: Vec<(String, Native)>,
  pub(crate) global_names: Vec<usize>,
  pub(crate) globals: Vec<Value>,
  pub(crate) handlers: Vec<Handler>,
  pub(crate) heap: Heap,
  pub(crate) host: BTreeMap<String, usize>,
  pub(crate) id: u64,
  pub(crate) input: Box<dyn BufRead>,
  pub(crate) loader: Option<Loader>,
  pub(crate) loans: Vec<Loan>,
  pub(crate) main: Namespace,
  pub(crate) modules: BTreeMap<String, Option<Namespace>>,
  pub(crate) names: IndexSet<String>,
  pub(crate) output: Box<dyn Write>,
  pub(crate) persistent: Vec<Weak<Cell<Value>>>,
  pub(crate) prototypes: Vec<Rc<Prototype>>,
  pub(crate) roots: Vec<Value>,
  stress: bool,
  pub(crate) structures: Vec<Structure>,
}

impl Default for Vm {
  fn default() -> Self {
    Self::new()
  }
}

impl Vm {
  pub(crate) const ERROR: usize = 0;

  pub(crate) fn compile(
    &mut self,
    name: &str,
    source: &str,
    namespace: Namespace,
    internal: bool,
  ) -> Result<Program> {
    let module = fy_syntax::parse(name, source)
      .map_err(|diagnostics| error::Syntax { diagnostics }.build())?;

    let script = Rc::new(Script {
      internal,
      name: name.into(),
      text: source.into(),
    });

    fy_compiler::compile(&script, &module, namespace, self).map_err(|failure| {
      match failure {
        Failure::Compile(errors) => error::Syntax {
          diagnostics: errors
            .into_iter()
            .map(|CompileError { kind, span }| {
              Diagnostic::new(name, &script.text, span, kind)
            })
            .collect::<Vec<Diagnostic>>(),
        }
        .build(),
        Failure::Import(error) => error,
      }
    })
  }

  pub(crate) fn define(&mut self, name: &str, value: Value) -> Result {
    ensure! {
      !self.host.contains_key(name),
      error::DuplicateName { name },
    }

    let index = self.global(name);

    self.globals[index] = value;

    self.host.insert(name.into(), index);

    Ok(())
  }

  pub fn fuel(&mut self, fuel: Option<u64>) {
    self.fuel = fuel;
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
    if !self.structures.is_empty() {
      return;
    }

    let Program {
      namespace,
      prototype,
    } = self
      .compile(
        "prelude.fy",
        include_str!("prelude.fy"),
        Namespace::default(),
        true,
      )
      .unwrap();

    self.execute(prototype).unwrap();

    self.roots.pop();

    self.builtins.extend(namespace.bindings.into_iter().map(
      |(name, binding)| {
        let binding = match binding {
          Binding::Global { index, .. } => Binding::Global {
            assignable: false,
            index,
          },
          binding => binding,
        };

        (name, binding)
      },
    ));
  }

  pub fn loader(&mut self, loader: impl Fn(&str) -> Result<String> + 'static) {
    self.loader = Some(Rc::new(loader));
  }

  pub fn new() -> Self {
    Self::with_config(Config::default())
  }

  pub fn output(&mut self, output: impl Write + 'static) {
    self.output = Box::new(output);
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
    self.define(name, Value::function(self.functions.len()))?;

    self.functions.push((name.into(), Native::new(function)));

    Ok(())
  }

  pub fn register<T: 'static>(&mut self, host_type: HostType<T>) -> Result {
    let HostType { members, name, .. } = host_type;

    let id = TypeId::of::<T>();

    ensure! {
      !self.classes.contains_key(&id),
      error::DuplicateType { name },
    }

    let mut class = Class {
      members: BTreeMap::new(),
      name,
    };

    for (name, member) in members {
      if let Member::Object {
        type_id, type_name, ..
      } = &member
      {
        ensure! {
          *type_id == id || self.classes.contains_key(type_id),
          error::UnregisteredType { name: *type_name },
        }
      }

      ensure! {
        !class.members.contains_key(&name),
        error::DuplicateMember { class: class.name, name },
      }

      class.members.insert(name, member);
    }

    self.classes.insert(id, Rc::new(class));

    Ok(())
  }

  pub(crate) fn reserve(&mut self, words: usize) {
    if !self.stress && !self.heap.is_full(words) {
      return;
    }

    let cells = self
      .persistent
      .iter()
      .filter_map(Weak::upgrade)
      .collect::<Vec<Rc<Cell<Value>>>>();

    let mut values =
      cells.iter().map(|cell| cell.get()).collect::<Vec<Value>>();

    self.heap.collect(
      self
        .roots
        .iter_mut()
        .chain(&mut self.constants)
        .chain(&mut self.globals)
        .chain(&mut values),
      words,
    );

    for (cell, value) in cells.iter().zip(values) {
      cell.set(value);
    }

    self.persistent = cells.iter().map(Rc::downgrade).collect();
  }

  pub(crate) fn root(&mut self, value: Value) -> Root {
    let value = Rc::new(Cell::new(value));

    self.persistent.push(Rc::downgrade(&value));

    Root { value, vm: self.id }
  }

  pub fn scope<'env, T>(
    &mut self,
    f: impl for<'scope> FnOnce(&mut Scope<'scope, 'env>) -> T,
  ) -> T {
    f(&mut Scope {
      environment: PhantomData,
      loans: self.loans.len(),
      roots: self.roots.len(),
      vm: self,
    })
  }

  #[cfg(test)]
  pub(crate) fn stress() -> Self {
    Self::with_config(Config { stress: true })
  }

  pub fn with_config(config: Config) -> Self {
    static ID: AtomicU64 = AtomicU64::new(0);

    let Config { stress } = config;

    let mut vm = Self {
      builtins: BTreeMap::new(),
      caught: None,
      classes: BTreeMap::new(),
      constants: Vec::new(),
      depth: 0,
      frames: Vec::new(),
      fuel: None,
      functions: Vec::new(),
      global_names: Vec::new(),
      globals: Vec::new(),
      handlers: Vec::new(),
      heap: Heap::new(),
      host: BTreeMap::new(),
      id: ID.fetch_add(1, atomic::Ordering::Relaxed),
      input: Box::new(io::empty()),
      loader: None,
      loans: Vec::new(),
      main: Namespace::default(),
      modules: BTreeMap::new(),
      names: IndexSet::new(),
      output: Box::new(io::stdout()),
      persistent: Vec::new(),
      prototypes: Vec::new(),
      roots: Vec::new(),
      stress,
      structures: Vec::new(),
    };

    vm.load_builtins();

    vm
  }
}

#[cfg(test)]
mod tests {
  use super::*;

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

  #[test]
  fn input() {
    let mut vm = Vm::stress();

    vm.input(io::Cursor::new("foo\r\n\nbar"));

    vm.scope(|scope| {
      let lines = scope
        .run("foo", "[(read-line) (read-line) (read-line) (read-line)]")
        .unwrap();

      assert_eq!(scope.display(lines), r#"["foo" "" "bar" nil]"#);
    });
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
