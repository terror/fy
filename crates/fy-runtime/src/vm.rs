use super::*;

pub struct Vm {
  pub(crate) classes: BTreeMap<TypeId, Rc<Class>>,
  pub(crate) functions: Vec<Native>,
  pub(crate) globals: BTreeMap<String, Value>,
  pub(crate) heap: Heap,
  pub(crate) id: u64,
  pub(crate) loans: Vec<Loan>,
  names: IndexSet<String>,
  pub(crate) persistent: Vec<Weak<Cell<Value>>>,
  pub(crate) roots: Vec<Value>,
  stress: bool,
}

impl Default for Vm {
  fn default() -> Self {
    Self::new()
  }
}

impl Vm {
  pub(crate) fn define(&mut self, name: &str, value: Value) -> Result {
    match self.globals.entry(name.into()) {
      Entry::Occupied(_) => Err(error::DuplicateName { name }.build()),
      Entry::Vacant(entry) => {
        entry.insert(value);
        Ok(())
      }
    }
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

  pub(crate) fn intern(&mut self, name: &str) -> usize {
    self.names.insert_full(name.into()).0
  }

  pub(crate) fn name(&self, index: usize) -> &str {
    &self.names[index]
  }

  pub fn new() -> Self {
    Self::with_config(Config::default())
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

    self.functions.push(Native::new(function));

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

    self
      .heap
      .collect(self.roots.iter_mut().chain(&mut values), words);

    for (cell, value) in cells.iter().zip(values) {
      cell.set(value);
    }

    self.persistent = cells.iter().map(Rc::downgrade).collect();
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

    Self {
      classes: BTreeMap::new(),
      functions: Vec::new(),
      globals: BTreeMap::new(),
      heap: Heap::new(),
      id: ID.fetch_add(1, atomic::Ordering::Relaxed),
      loans: Vec::new(),
      names: IndexSet::new(),
      persistent: Vec::new(),
      roots: Vec::new(),
      stress,
    }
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
