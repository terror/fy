use super::*;

pub struct Scope<'scope, 'env: 'scope> {
  pub(crate) environment: PhantomData<fn(&'env ()) -> &'env ()>,
  pub(crate) roots: usize,
  pub(crate) vm: &'scope mut Vm,
}

impl<'scope> Scope<'scope, '_> {
  pub(crate) fn allocate<'a>(
    &mut self,
    header: Header,
    object: impl FnOnce(&Self) -> Object<'a>,
  ) -> Handle<'scope> {
    self.vm.reserve(header.size());

    let object = object(self);

    let value = self.vm.heap.allocate(object);

    self.push(value)
  }

  pub fn call(
    &mut self,
    function: Handle,
    arguments: &[Handle],
  ) -> Result<Handle<'scope>> {
    let Unpacked::Function(index) = self.resolve(function).unpack() else {
      return Err(self.unexpected_kind(Kind::Function, function));
    };

    let native = self.vm.functions[index].clone();

    self.enter(arguments, |scope, arguments| native.call(scope, arguments))
  }

  pub fn cons(
    &mut self,
    first: Handle,
    rest: Handle,
  ) -> Result<Handle<'scope>> {
    if self.kind(rest) != Kind::List {
      return Err(self.unexpected_kind(Kind::List, rest));
    }

    Ok(self.allocate(Header::Pair, |scope| Object::Pair {
      first: scope.resolve(first),
      rest: scope.resolve(rest),
    }))
  }

  pub(crate) fn enter(
    &mut self,
    arguments: &[Handle],
    f: impl for<'inner> FnOnce(
      &mut Scope<'inner, '_>,
      &[Handle<'inner>],
    ) -> Result<Handle<'inner>>,
  ) -> Result<Handle<'scope>> {
    self.escape(|scope| {
      let arguments = arguments
        .iter()
        .map(|argument| {
          let value = scope.resolve(*argument);

          scope.push(value)
        })
        .collect::<Vec<Handle>>();

      f(scope, &arguments)
    })
  }

  pub fn escape(
    &mut self,
    f: impl for<'inner> FnOnce(&mut Scope<'inner, '_>) -> Result<Handle<'inner>>,
  ) -> Result<Handle<'scope>> {
    let value =
      self.scope(|scope| f(scope).map(|handle| scope.resolve(handle)))?;

    Ok(self.push(value))
  }

  pub fn extract<T: FromValue>(&mut self, handle: Handle) -> Result<T> {
    T::from_value(handle, self)
  }

  pub fn first(&mut self, list: Handle) -> Result<Handle<'scope>> {
    let (first, _) = self.pair(list)?.context(error::EmptyList)?;

    Ok(self.push(first))
  }

  pub fn global(&mut self, name: &str) -> Result<Handle<'scope>> {
    let value = *self
      .vm
      .globals
      .get(name)
      .context(error::UndefinedName { name })?;

    Ok(self.push(value))
  }

  pub fn handle(&mut self, root: &Root) -> Handle<'scope> {
    assert_eq!(root.vm, self.vm.id, "root belongs to a different VM");

    self.push(root.value.get())
  }

  pub fn kind(&self, handle: Handle) -> Kind {
    match self.resolve(handle).unpack() {
      Unpacked::Boolean(_) => Kind::Boolean,
      Unpacked::EmptyList => Kind::List,
      Unpacked::Float(_) => Kind::Float,
      Unpacked::Function(_) => Kind::Function,
      Unpacked::Integer(_) => Kind::Integer,
      Unpacked::Nil => Kind::Nil,
      Unpacked::Object(address) => match self.vm.heap.get(address) {
        Object::Integer(_) => Kind::Integer,
        Object::Pair { .. } => Kind::List,
        Object::String(_) => Kind::String,
      },
    }
  }

  pub fn list(&mut self, items: &[Handle]) -> Handle<'scope> {
    self.vm.reserve(Header::Pair.size() * items.len());

    let list = items.iter().rev().fold(Value::EMPTY_LIST, |rest, item| {
      let first = self.resolve(*item);

      self.vm.heap.allocate(Object::Pair { first, rest })
    });

    self.push(list)
  }

  pub(crate) fn pair(&self, list: Handle) -> Result<Option<(Value, Value)>> {
    match self.resolve(list).unpack() {
      Unpacked::EmptyList => Ok(None),
      Unpacked::Object(address)
        if let Object::Pair { first, rest } = self.vm.heap.get(address) =>
      {
        Ok(Some((first, rest)))
      }
      _ => Err(self.unexpected_kind(Kind::List, list)),
    }
  }

  pub(crate) fn push(&mut self, value: Value) -> Handle<'scope> {
    self.vm.roots.push(value);

    Handle {
      index: self.vm.roots.len() - 1,
      marker: PhantomData,
      vm: self.vm.id,
    }
  }

  pub(crate) fn replace(&mut self, handle: Handle, value: Value) {
    self.vm.roots[handle.index] = value;
  }

  pub(crate) fn resolve(&self, handle: Handle) -> Value {
    assert_eq!(handle.vm, self.vm.id, "handle belongs to a different VM");

    self.vm.roots[handle.index]
  }

  pub fn rest(&mut self, list: Handle) -> Result<Handle<'scope>> {
    let (_, rest) = self.pair(list)?.context(error::EmptyList)?;

    Ok(self.push(rest))
  }

  pub fn root(&mut self, handle: Handle) -> Root {
    let value = Rc::new(Cell::new(self.resolve(handle)));

    self.vm.persistent.push(Rc::downgrade(&value));

    Root {
      value,
      vm: self.vm.id,
    }
  }

  pub fn scope<'inner, T>(
    &mut self,
    f: impl for<'a> FnOnce(&mut Scope<'a, 'inner>) -> T,
  ) -> T {
    self.vm.scope(f)
  }

  pub(crate) fn unexpected_kind(
    &self,
    expected: Kind,
    handle: Handle,
  ) -> Error {
    error::UnexpectedKind {
      actual: self.kind(handle),
      expected,
    }
    .build()
  }

  pub fn value(&mut self, value: impl IntoValue) -> Result<Handle<'scope>> {
    value.into_value(self)
  }
}

impl Drop for Scope<'_, '_> {
  fn drop(&mut self) {
    self.vm.roots.truncate(self.roots);
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[track_caller]
  fn error(f: impl FnOnce(&mut Scope) -> Result, expected: &str) {
    assert_eq!(Vm::stress().scope(f).unwrap_err().to_string(), expected);
  }

  #[test]
  fn errors() {
    error(
      |scope| {
        let handle = scope.value("foo")?;
        scope.extract::<bool>(handle).map(|_| ())
      },
      "expected boolean, found string",
    );

    error(
      |scope| {
        let handle = scope.value(1.0)?;
        scope.extract::<i64>(handle).map(|_| ())
      },
      "expected integer, found float",
    );

    error(
      |scope| {
        let handle = scope.value(256)?;
        scope.extract::<u8>(handle).map(|_| ())
      },
      "integer 256 is out of range for `u8`",
    );

    error(
      |scope| scope.value(u64::MAX).map(|_| ()),
      "integer 18446744073709551615 is out of range for `i64`",
    );

    error(
      |scope| {
        let list = scope.list(&[]);
        scope.first(list).map(|_| ())
      },
      "list is empty",
    );

    error(
      |scope| {
        let list = scope.value(())?;
        scope.rest(list).map(|_| ())
      },
      "expected list, found nil",
    );

    error(
      |scope| {
        let handle = scope.value(true)?;
        scope.cons(handle, handle).map(|_| ())
      },
      "expected list, found boolean",
    );
  }

  #[test]
  #[should_panic(expected = "handle belongs to a different VM")]
  fn handles_belong_to_one_vm() {
    Vm::new().scope(|foo| {
      let handle = foo.value(()).unwrap();

      Vm::new().scope(|bar| bar.kind(handle));
    });
  }

  #[test]
  fn handles_survive_collection() {
    Vm::stress().scope(|scope| {
      let foo = scope.value("foo").unwrap();
      let bar = scope.value("bar").unwrap();
      let list = scope.list(&[bar]);
      let list = scope.cons(foo, list).unwrap();

      assert_eq!(scope.extract::<Vec<String>>(list).unwrap(), ["foo", "bar"]);

      let rest = scope.rest(list).unwrap();
      let first = scope.first(rest).unwrap();

      assert_eq!(scope.extract::<String>(first).unwrap(), "bar");
    });
  }

  #[test]
  fn kinds() {
    #[track_caller]
    fn case(value: impl IntoValue, expected: &str) {
      Vm::stress().scope(|scope| {
        let handle = scope.value(value).unwrap();

        assert_eq!(scope.kind(handle).to_string(), expected);
      });
    }

    case("foo", "string");
    case((), "nil");
    case(0, "integer");
    case(0.0, "float");
    case(Vec::<i64>::new(), "list");
    case(i64::MAX, "integer");
    case(true, "boolean");
    case(vec![0], "list");
  }

  #[test]
  fn nested_scopes_release_handles() {
    let mut vm = Vm::stress();

    vm.scope(|scope| {
      let foo = scope.value("foo").unwrap();

      let bar = scope
        .escape(|scope| {
          scope.value("baz")?;
          scope.value("bar")
        })
        .unwrap();

      assert_eq!(scope.vm.roots.len(), 2);
      assert_eq!(scope.extract::<String>(foo).unwrap(), "foo");
      assert_eq!(scope.extract::<String>(bar).unwrap(), "bar");
    });

    assert_eq!(vm.roots, Vec::<Value>::new());
  }

  #[test]
  fn roots_outlive_scopes() {
    let mut vm = Vm::stress();

    let root = vm.scope(|scope| {
      let handle = scope.value("foo").unwrap();

      scope.root(handle)
    });

    vm.scope(|scope| {
      scope.value("bar").unwrap();

      let handle = scope.handle(&root);

      assert_eq!(scope.extract::<String>(handle).unwrap(), "foo");
    });

    drop(root);

    vm.reserve(0);

    assert!(vm.persistent.is_empty());
  }

  #[test]
  fn round_trip() {
    #[track_caller]
    fn case<T>(value: T)
    where
      T: Clone + fmt::Debug + FromValue + IntoValue + PartialEq,
    {
      Vm::stress().scope(|scope| {
        let handle = scope.value(value.clone()).unwrap();

        assert_eq!(scope.extract::<T>(handle).unwrap(), value);
      });
    }

    case("foo".to_string());
    case(-1.5);
    case(None::<i64>);
    case(Some(1));
    case(i64::MAX);
    case(i64::MIN);
    case(true);
    case(u8::MAX);
    case(vec![vec!["foo".to_string()], vec![]]);
  }
}
