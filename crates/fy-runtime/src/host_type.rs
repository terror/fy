use super::*;

pub struct HostType<T> {
  marker: PhantomData<fn(&mut T)>,
  pub(crate) members: Vec<(String, Member<(TypeId, &'static str)>)>,
  pub(crate) name: String,
}

impl<T: 'static> HostType<T> {
  #[must_use]
  pub fn field<F>(
    self,
    name: &str,
    project: impl for<'a> Fn(&'a mut T) -> &'a mut F + 'static,
  ) -> Self
  where
    F: Clone + FromValue + IntoValue + 'static,
  {
    let project = Rc::new(project);

    let get = {
      let project = project.clone();

      Native::new(move |scope, arguments| {
        let [receiver] = crate::arguments(arguments)?;

        scope
          .borrow(receiver, |value, _| project(value).clone())?
          .into_value(scope)
      })
    };

    let set = Native::new(move |scope, arguments| {
      let [receiver, value] = crate::arguments(arguments)?;

      let value = scope.extract::<F>(value)?;

      scope
        .borrow(receiver, |target, _| *project(target) = value)?
        .into_value(scope)
    });

    self.member(name, Member::Field { get, set })
  }

  fn member(self, name: &str, member: Member<(TypeId, &'static str)>) -> Self {
    let mut members = self.members;

    members.push((name.into(), member));

    Self { members, ..self }
  }

  #[must_use]
  pub fn method<Signature>(
    self,
    name: &str,
    method: impl Method<T, Signature>,
  ) -> Self {
    let native = Native::new(move |scope, arguments| {
      let (receiver, arguments) = arguments.split_first().unwrap();

      method.call(scope, *receiver, arguments)
    });

    self.member(name, Member::Method(native))
  }

  pub fn new(name: &str) -> Self {
    Self {
      marker: PhantomData,
      members: Vec::new(),
      name: name.into(),
    }
  }

  #[must_use]
  pub fn object<F: 'static>(
    self,
    name: &str,
    project: impl for<'a> Fn(&'a mut T) -> &'a mut F + 'static,
  ) -> Self {
    self.member(
      name,
      Member::Object {
        class: (TypeId::of::<F>(), type_name::<F>()),
        projection: Projection::new(move |value| {
          project(value.downcast_mut().unwrap())
        }),
      },
    )
  }

  #[must_use]
  pub fn raw_method(
    self,
    name: &str,
    method: impl for<'scope, 'env> Fn(
      &mut T,
      &mut Scope<'scope, 'env>,
      &[Handle<'scope>],
    ) -> Result<Handle<'scope>>
    + 'static,
  ) -> Self {
    let native = Native::new(move |scope, arguments| {
      let (receiver, arguments) = arguments.split_first().unwrap();

      scope.borrow(*receiver, |value, scope| method(value, scope, arguments))?
    });

    self.member(name, Member::Method(native))
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  struct Foo {
    bar: Bar,
    count: i64,
  }

  struct Bar {
    title: String,
  }

  fn foo() -> Foo {
    Foo {
      bar: Bar {
        title: "bar".into(),
      },
      count: 1,
    }
  }

  fn vm() -> Vm {
    let mut vm = Vm::stress();

    vm.register(
      HostType::<Bar>::new("Bar").field("title", |bar| &mut bar.title),
    )
    .unwrap();

    vm.register(
      HostType::<Foo>::new("Foo")
        .field("count", |foo| &mut foo.count)
        .method("add", |foo: &mut Foo, n: i64| {
          foo.count += n;
          foo.count
        })
        .object("bar", |foo| &mut foo.bar)
        .raw_method("with", |foo, scope, arguments| {
          let [function] = crate::arguments(arguments)?;

          let count = scope.value(foo.count)?;

          scope.call(function, &[count])
        }),
    )
    .unwrap();

    vm
  }

  #[test]
  fn borrows_are_released_after_errors() {
    let mut vm = vm();

    vm.function("peek", |_: i64| ()).unwrap();

    vm.raw_function("reenter", |scope, _| {
      let foo = scope.global("foo")?;

      scope.get(foo, "count")
    })
    .unwrap();

    let mut foo = foo();

    vm.scope(|scope| {
      let foo = scope.lend("foo", &mut foo).unwrap();

      let reenter = scope.global("reenter").unwrap();

      assert_eq!(
        scope
          .invoke(foo, "with", &[reenter])
          .unwrap_err()
          .to_string(),
        "`foo` is already borrowed"
      );

      let peek = scope.global("peek").unwrap();

      let result = scope.invoke(foo, "with", &[peek]).unwrap();

      assert_eq!(scope.kind(result), Kind::Nil);
    });
  }

  #[test]
  fn errors() {
    #[track_caller]
    fn case(
      f: impl for<'scope> FnOnce(
        &mut Scope<'scope, '_>,
        Handle<'scope>,
      ) -> Result<Handle<'scope>>,
      expected: &str,
    ) {
      let mut foo = foo();

      vm().scope(|scope| {
        let foo = scope.lend("foo", &mut foo).unwrap();

        assert_eq!(f(scope, foo).unwrap_err().to_string(), expected);
      });
    }

    case(
      |scope, foo| scope.get(foo, "add"),
      "`add` is a method of `Foo` and must be called",
    );

    case(
      |scope, foo| scope.get(foo, "baz"),
      "`Foo` has no field or method `baz`",
    );

    case(
      |scope, foo| scope.invoke(foo, "add", &[]),
      "expected 1 argument, found 0",
    );

    case(
      |scope, foo| scope.invoke(foo, "count", &[]),
      "expected function, found integer",
    );

    case(
      |scope, foo| {
        let value = scope.value(1)?;
        scope.set(foo, "add", value).map(|()| value)
      },
      "`add` of `Foo` can't be assigned",
    );

    case(
      |scope, foo| {
        let value = scope.value(1)?;
        scope.set(foo, "bar", value).map(|()| value)
      },
      "`bar` of `Foo` can't be assigned",
    );

    case(
      |scope, foo| {
        let value = scope.value("bar")?;
        scope.set(foo, "count", value).map(|()| value)
      },
      "expected integer, found string",
    );

    case(
      |scope, _| {
        let value = scope.value("bar")?;
        scope.get(value, "bar")
      },
      "expected host value, found string",
    );
  }

  #[test]
  fn loans_end_with_their_scope() {
    let mut vm = vm();

    let mut foo = foo();

    let bar = vm.scope(|scope| {
      let foo = scope.lend("foo", &mut foo).unwrap();

      let bar = scope.get(foo, "bar").unwrap();

      assert_eq!(scope.kind(bar), Kind::Host);

      scope.root(bar)
    });

    vm.scope(|scope| {
      let bar = scope.handle(&bar);

      assert_eq!(
        scope.get(bar, "title").unwrap_err().to_string(),
        "`foo` is not lent"
      );
    });

    foo.bar.title = "baz".into();

    vm.scope(|scope| {
      scope.lend("foo", &mut foo).unwrap();

      let bar = scope.handle(&bar);

      let title = scope.get(bar, "title").unwrap();

      assert_eq!(scope.extract::<String>(title).unwrap(), "baz");
    });
  }

  #[test]
  fn loans_end_when_scopes_panic() {
    let mut vm = vm();

    let mut foo = foo();

    panic::catch_unwind(AssertUnwindSafe(|| {
      vm.scope(|scope| {
        scope.lend("foo", &mut foo).unwrap();
        panic!("bar");
      });
    }))
    .unwrap_err();

    assert_eq!(vm.loans.len(), 0);
  }

  #[cfg_attr(miri, ignore)]
  #[test]
  fn panics_leave_no_trace() {
    let mut vm = vm();

    vm.function("bar", || -> i64 { panic!("baz") }).unwrap();

    let mut foo = foo();

    vm.scope(|scope| {
      scope.lend("foo", &mut foo).unwrap();

      panic::catch_unwind(AssertUnwindSafe(|| {
        scope
          .run(
            "foo",
            "(import host/foo)
             (define (f _) (bar) 1)
             (try (foo.with f) (catch _ => 1))",
          )
          .map(|_| ())
      }))
      .unwrap_err();

      assert_eq!(scope.vm.depth, 0);
      assert_eq!(scope.vm.frames.len(), 0);
      assert_eq!(scope.vm.handlers.len(), 0);

      let foo = scope.global("foo").unwrap();

      let count = scope.get(foo, "count").unwrap();

      assert_eq!(scope.extract::<i64>(count).unwrap(), 1);
    });
  }

  #[test]
  fn paths_are_live() {
    let mut vm = vm();

    let mut foo = foo();

    vm.scope(|scope| {
      let foo = scope.lend("foo", &mut foo).unwrap();

      let two = scope.value(2).unwrap();

      let count = scope.invoke(foo, "add", &[two]).unwrap();

      assert_eq!(scope.extract::<i64>(count).unwrap(), 3);

      scope.set(foo, "count", two).unwrap();

      let bar = scope.get(foo, "bar").unwrap();

      let title = scope.value("baz").unwrap();

      scope.set(bar, "title", title).unwrap();
    });

    assert_eq!(foo.count, 2);
    assert_eq!(foo.bar.title, "baz");
  }

  #[test]
  fn registration_errors() {
    #[track_caller]
    fn case<T: 'static>(host_type: HostType<T>, expected: &str) {
      assert_eq!(vm().register(host_type).unwrap_err().to_string(), expected);
    }

    case(HostType::<Foo>::new("Foo"), "`Foo` is already registered");

    case(
      HostType::<()>::new("Baz")
        .method("foo", |(): &mut ()| ())
        .method("foo", |(): &mut ()| ()),
      "`Baz` has more than one member named `foo`",
    );

    case(
      HostType::<(String,)>::new("Baz").object("foo", |baz| &mut baz.0),
      "type `alloc::string::String` is not registered",
    );
  }

  #[test]
  fn slot_errors() {
    let mut vm = vm();

    vm.function("bar", || ()).unwrap();

    let (mut a, mut b, mut c) = (foo(), foo(), ());

    vm.scope(|scope| {
      scope.lend("foo", &mut a).unwrap();

      assert_eq!(
        scope.scope(|scope| scope.lend("foo", &mut b).unwrap_err().to_string()),
        "`foo` is already lent"
      );

      assert_eq!(
        scope.lend("bar", &mut b).unwrap_err().to_string(),
        "`bar` is already defined"
      );

      assert_eq!(
        scope.lend("baz", &mut c).unwrap_err().to_string(),
        "type `()` is not registered"
      );
    });
  }
}
