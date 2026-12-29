use super::*;

pub struct Scope<'scope, 'env: 'scope> {
  pub(crate) environment: PhantomData<fn(&'env ()) -> &'env ()>,
  pub(crate) loans: usize,
  pub(crate) roots: usize,
  pub(crate) vm: &'scope mut Vm,
}

impl<'scope, 'env> Scope<'scope, 'env> {
  pub(crate) fn allocate<'a>(
    &mut self,
    header: Header,
    object: impl FnOnce(&Self) -> Object<'a>,
  ) -> Result<Handle<'scope>> {
    self.vm.store.reserve(header.size())?;

    let object = object(self);

    let value = self.vm.store.heap.allocate(object);

    Ok(self.push(value))
  }

  pub(crate) fn borrow<T: 'static, U>(
    &mut self,
    receiver: Handle,
    f: impl FnOnce(&mut T, &mut Self) -> U,
  ) -> Result<U> {
    let Location {
      loan, projections, ..
    } = self.locate(receiver)?;

    ensure! {
      self.vm.loans[loan].value.is_some(),
      error::Borrowed { name: self.vm.store.name(self.vm.loans[loan].name) },
    }

    let mut guard = Guard::new(self, (loan, None), |scope, (loan, value)| {
      mem::swap(&mut scope.vm.loans[*loan].value, value);
    });

    let target = projections.iter().fold(
      &mut **guard.state.1.as_mut().unwrap(),
      |value, projection| projection.apply(value),
    );

    Ok(f(target.downcast_mut().unwrap(), guard.target))
  }

  pub fn call(
    &mut self,
    function: Handle,
    arguments: &[Handle],
  ) -> Result<Handle<'scope>> {
    let function = self.resolve(function);

    let arguments = arguments
      .iter()
      .map(|argument| self.resolve(*argument))
      .collect::<Vec<Value>>();

    let is_recorded = self
      .vm
      .record_host(|vm| vm.call_entry(function, &arguments))?;

    self.vm.store.roots.push(function);

    let start = self.vm.store.roots.len();

    self.vm.store.roots.extend(arguments);

    let result = self.vm.apply(start);

    if is_recorded {
      self.vm.record_interrupt()?;
    }

    result?;

    let value = self.vm.store.roots.pop().unwrap();

    Ok(self.push(value))
  }

  pub(crate) fn call_native(
    &mut self,
    native: &Native,
    start: usize,
  ) -> Result<Handle<'scope>> {
    let count = self.vm.store.roots.len() - start;

    let few = [0, 1, 2, 3].map(|offset| self.handle_at(start + offset));

    match few.get(..count) {
      None => native.call(self, &self.handles(start)),
      Some(handles) => native.call(self, handles),
    }
  }

  pub(crate) fn column(
    &mut self,
    map: Handle,
    index: usize,
  ) -> Result<Handle<'scope>> {
    let count = self.vm.store.map_entries(self.resolve(map))?.len() / 2;

    self.vm.store.reserve(count * Header::Pair.size())?;

    let column = self
      .vm
      .store
      .map_entries(self.resolve(map))?
      .chunks(2)
      .map(|entry| entry[index])
      .collect::<Vec<Value>>();

    let list = self.vm.store.list(&column);

    Ok(self.push(list))
  }

  pub fn cons(
    &mut self,
    first: Handle,
    rest: Handle,
  ) -> Result<Handle<'scope>> {
    if self.kind(rest) != Kind::List {
      return Err(self.unexpected_kind(Kind::List, rest));
    }

    self.allocate(Header::Pair, |scope| Object::Pair {
      first: scope.resolve(first),
      rest: scope.resolve(rest),
    })
  }

  pub fn display(&self, handle: Handle) -> String {
    self.vm.store.display(self.resolve(handle), true)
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

  pub fn entries(
    &mut self,
    map: Handle,
  ) -> Result<Vec<(Handle<'scope>, Handle<'scope>)>> {
    let entries = self.vm.store.map_entries(self.resolve(map))?.into_owned();

    Ok(
      entries
        .as_chunks::<2>()
        .0
        .iter()
        .map(|[key, value]| (self.push(*key), self.push(*value)))
        .collect(),
    )
  }

  pub fn escape(
    &mut self,
    f: impl for<'inner> FnOnce(&mut Scope<'inner, '_>) -> Result<Handle<'inner>>,
  ) -> Result<Handle<'scope>> {
    let value =
      self.scope(|scope| f(scope).map(|handle| scope.resolve(handle)))?;

    Ok(self.push(value))
  }

  pub fn evaluate(
    &mut self,
    context: Context,
    name: &str,
    source: &str,
  ) -> Result<Handle<'scope>> {
    self.vm.load_prelude();

    let (origin, variables) = match context {
      Context::Call(Call {
        frame, variables, ..
      }) => (
        self.vm.store.prototypes[frame.prototype]
          .script
          .origin
          .clone(),
        variables.as_slice(),
      ),
      Context::Main => (Origin::Main, [].as_slice()),
      Context::Module(module) => (Origin::Module(module.into()), [].as_slice()),
    };

    let (outer, places): (Vec<Outer>, Vec<Place>) = variables
      .iter()
      .map(|Variable { name, place, .. }| {
        let outer = Outer {
          assignable: self.vm.store.is_assignable(*place),
          name: name.clone(),
        };

        (outer, *place)
      })
      .unzip();

    let namespace = self.vm.modules.namespace(&origin)?.clone();

    let is_recorded = self.vm.record_host(|_| {
      Ok(Some(Entry::Run {
        module: match &origin {
          Origin::Main | Origin::Prelude => None,
          Origin::Module(module) => Some(module.clone()),
        },
        name: name.into(),
        source: source.into(),
      }))
    })?;

    let result = self
      .vm
      .compile(name, source, namespace, origin.clone(), &outer)
      .and_then(|program| {
        self.vm.install(&origin, &program)?;

        self.vm.execute(program.prototype, &places)
      });

    if is_recorded {
      self.vm.record_interrupt()?;
    }

    result?;

    let value = self.vm.store.roots.pop().unwrap();

    Ok(self.push(value))
  }

  pub fn extract<T: FromValue>(&mut self, handle: Handle) -> Result<T> {
    T::from_value(handle, self)
  }

  pub fn file(&self, function: Handle) -> Option<&str> {
    let address = self.resolve(function).as_object()?;

    let Object::Closure { prototype, .. } = self.vm.store.heap.get(address)
    else {
      return None;
    };

    Some(&self.vm.store.prototypes[prototype].script.name)
  }

  pub fn first(&mut self, list: Handle) -> Result<Handle<'scope>> {
    let (first, _) = self.pair(list)?.context(error::EmptyList)?;

    Ok(self.push(first))
  }

  pub fn get(&mut self, object: Handle, name: &str) -> Result<Handle<'scope>> {
    let class = self.locate(object)?.class;

    match class.member(name)? {
      Member::Field { get, .. } => self.enter(&[object], |scope, arguments| {
        scope.host(|scope| get.call(scope, arguments))
      }),
      Member::Method(_) => Err(
        error::UncalledMethod {
          class: &class.name,
          name,
        }
        .build(),
      ),
      Member::Object { .. } => {
        let name = self.vm.store.intern(name);

        self.allocate(Header::Place, |scope| Object::Place {
          name,
          parent: scope.resolve(object),
        })
      }
    }
  }

  pub fn global(&mut self, name: &str) -> Result<Handle<'scope>> {
    let binding = self
      .vm
      .modules
      .main
      .bindings
      .get(&name.into())
      .cloned()
      .or_else(|| {
        self.vm.host.get(name).map(|index| Binding::Global {
          assignable: false,
          index: *index,
        })
      })
      .or_else(|| self.vm.builtins.get(name).cloned())
      .context(error::UndefinedName { name })?;

    let value = match binding {
      Binding::Global { index, .. } => self.vm.store.globals[index],
      Binding::Structure(index) => Value::structure(index),
      Binding::Host | Binding::Macro(_) | Binding::Module(_) => {
        Value::UNDEFINED
      }
    };

    ensure! {
      value != Value::UNDEFINED,
      error::UndefinedName { name },
    }

    Ok(self.push(value))
  }

  pub fn handle(&mut self, root: &Root) -> Handle<'scope> {
    let value = self
      .vm
      .store
      .unroot(root)
      .expect("root belongs to a different VM");

    self.push(value)
  }

  fn handle_at(&self, index: usize) -> Handle<'scope> {
    Handle {
      index,
      marker: PhantomData,
      vm: self.vm.store.id,
    }
  }

  pub(crate) fn handles(&self, start: usize) -> Vec<Handle<'scope>> {
    (start..self.vm.store.roots.len())
      .map(|index| self.handle_at(index))
      .collect()
  }

  pub(crate) fn host(
    &mut self,
    f: impl FnOnce(&mut Self) -> Result<Handle<'scope>>,
  ) -> Result<Handle<'scope>> {
    if self.vm.depth == 0 || self.vm.tape.is_inside() {
      return f(self);
    }

    if let Some(entry) = self.vm.play()? {
      return self.play_host(entry);
    }

    if matches!(self.vm.tape, Tape::Record(_)) {
      self.record(f)
    } else {
      f(self)
    }
  }

  pub fn interruptible<T>(
    &mut self,
    interrupt: &Interrupt,
    f: impl FnOnce(&mut Self) -> T,
  ) -> T {
    let guard =
      Guard::new(self, Some(interrupt.clone()), |scope, interrupt| {
        mem::swap(&mut scope.vm.store.meter.interrupt, interrupt);
        scope.vm.meter();
      });

    f(guard.target)
  }

  pub fn invoke(
    &mut self,
    object: Handle,
    name: &str,
    arguments: &[Handle],
  ) -> Result<Handle<'scope>> {
    let class = self.locate(object)?.class;

    if let Member::Method(method) = class.member(name)? {
      let arguments = iter::once(object)
        .chain(arguments.iter().copied())
        .collect::<Vec<Handle>>();

      self.enter(&arguments, |scope, arguments| {
        scope.host(|scope| method.call(scope, arguments))
      })
    } else {
      let function = self.get(object, name)?;

      self.call(function, arguments)
    }
  }

  pub(crate) fn is_method(&self, object: Handle, name: &str) -> Result<bool> {
    let class = self.locate(object)?.class;

    Ok(matches!(class.member(name)?, Member::Method(_)))
  }

  pub fn items(&mut self, list: Handle) -> Result<Vec<Handle<'scope>>> {
    let items = self.vm.store.items(self.resolve(list))?;

    Ok(items.into_iter().map(|item| self.push(item)).collect())
  }

  pub(crate) fn join(
    &self,
    handles: &[Handle],
    separator: &str,
  ) -> Result<String> {
    let values = handles
      .iter()
      .map(|handle| self.resolve(*handle))
      .collect::<Vec<Value>>();

    self.vm.store.join(&values, separator)
  }

  pub fn kind(&self, handle: Handle) -> Kind {
    self.vm.store.kind(self.resolve(handle))
  }

  pub fn lend<T: 'static>(
    &mut self,
    name: &str,
    value: &'env mut T,
  ) -> Result<Handle<'scope>> {
    let class =
      self
        .vm
        .class(TypeId::of::<T>())
        .context(error::UnregisteredType {
          name: type_name::<T>(),
        })?;

    let slot = self.vm.slot(name)?;

    #[expect(unsafe_code)]
    let loan = unsafe { Loan::new(class, self.vm.store.intern(name), value) };

    self.vm.loans.push(loan);

    Ok(self.push(slot))
  }

  pub fn list(&mut self, items: &[Handle]) -> Result<Handle<'scope>> {
    self.vm.store.reserve(Header::Pair.size() * items.len())?;

    let list = items.iter().rev().fold(Value::EMPTY_LIST, |rest, item| {
      let first = self.resolve(*item);

      self.vm.store.heap.allocate(Object::Pair { first, rest })
    });

    Ok(self.push(list))
  }

  fn locate(&self, object: Handle) -> Result<Location> {
    let mut path = Vec::new();

    let mut value = self.resolve(object);

    let slot = loop {
      match value.unpack() {
        Unpacked::Object(address)
          if let Object::Place { name, parent } =
            self.vm.store.heap.get(address) =>
        {
          path.push(name);
          value = parent;
        }
        Unpacked::Slot(slot) => break slot,
        _ => return Err(self.unexpected_kind(Kind::Host, object)),
      }
    };

    let loan = self
      .vm
      .loans
      .iter()
      .position(|loan| loan.name == slot)
      .with_context(|| error::NotLent {
        name: self.vm.store.name(slot),
      })?;

    let mut class = &self.vm.classes[self.vm.loans[loan].class];

    let mut projections = Vec::new();

    for name in path.into_iter().rev() {
      let name = self.vm.store.name(name);

      let Member::Object {
        class: inner,
        projection,
      } = class.member(name)?
      else {
        return Err(
          error::UndefinedMember {
            class: &class.name,
            name,
          }
          .build(),
        );
      };

      projections.push(projection.clone());

      class = &self.vm.classes[*inner];
    }

    Ok(Location {
      class: class.clone(),
      loan,
      projections,
    })
  }

  pub fn map(
    &mut self,
    entries: &[(Handle, Handle)],
  ) -> Result<Handle<'scope>> {
    self.vm.store.reserve(Store::MAP_WORDS)?;

    let map = self.vm.store.allocate_map(&[])?;

    let map = self.push(map);

    for (key, value) in entries {
      self.vm.store.reserve(Store::MAP_WORDS)?;

      let value = self.vm.store.map_put(
        self.resolve(map),
        self.resolve(*key),
        self.resolve(*value),
      )?;

      self.replace(map, value);
    }

    Ok(map)
  }

  pub(crate) fn pair(&self, list: Handle) -> Result<Option<(Value, Value)>> {
    match self.resolve(list).unpack() {
      Unpacked::EmptyList => Ok(None),
      Unpacked::Object(address)
        if let Object::Pair { first, rest } =
          self.vm.store.heap.get(address) =>
      {
        Ok(Some((first, rest)))
      }
      _ => Err(self.unexpected_kind(Kind::List, list)),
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
      Entry::Start { names, seed } => self.vm.start(&names, seed),
      Entry::Type { members, name } => {
        self.vm.replay_type(members, name);
        Ok(())
      }
      Entry::Fail(_)
      | Entry::Input(_)
      | Entry::Interrupt(_)
      | Entry::Module { .. }
      | Entry::Raise(_)
      | Entry::Return(_) => Err(error::Diverged.build()),
    }
  }

  fn play_host(&mut self, entry: Entry) -> Result<Handle<'scope>> {
    match entry {
      Entry::Fail(message) => Err(error::Host { message }.build()),
      Entry::Interrupt(None) => {
        self.vm.store.meter.progress.finish();

        Err(
          error::Interrupted {
            vm: self.vm.store.id,
          }
          .build(),
        )
      }
      Entry::Raise(value) => {
        let value = value.value(self.vm)?;

        Err(self.vm.store.raised(value))
      }
      Entry::Return(value) => {
        let value = value.value(self.vm)?;

        Ok(self.push(value))
      }
      Entry::Call { .. }
      | Entry::Function(_)
      | Entry::Input(_)
      | Entry::Interrupt(Some(_))
      | Entry::Limits { .. }
      | Entry::Loans(_)
      | Entry::Module { .. }
      | Entry::Run { .. }
      | Entry::Start { .. }
      | Entry::Type { .. } => Err(error::Diverged.build()),
    }
  }

  pub fn poll(&mut self) -> Result {
    self.vm.checkpoint()
  }

  pub(crate) fn push(&mut self, value: Value) -> Handle<'scope> {
    self.vm.store.roots.push(value);

    self.handle_at(self.vm.store.roots.len() - 1)
  }

  fn record(
    &mut self,
    f: impl FnOnce(&mut Self) -> Result<Handle<'scope>>,
  ) -> Result<Handle<'scope>> {
    let state = (Cell::new(None), true, Progress::default());

    let guard = Guard::new(self, state, |scope, (fuel, inside, progress)| {
      mem::swap(&mut scope.vm.store.meter.fuel, fuel);
      mem::swap(&mut scope.vm.store.meter.progress, progress);

      if let Tape::Record(recorder) = &mut scope.vm.tape {
        mem::swap(&mut recorder.inside, inside);
      }
    });

    let result = f(guard.target);

    drop(guard);

    let result = result.map_err(|error| self.vm.store.adopt(error));

    let entry = match &result {
      Err(Error::Interrupted { .. }) => Entry::Interrupt(None),
      Err(error) if error.is_fatal() => return result,
      Err(Error::Raised { value, .. })
        if let value = self.vm.store.unroot(value)?
          && !self.vm.store.is_instance(value, Store::ERROR) =>
      {
        Entry::Raise(Plain::new(self.vm, value)?)
      }
      Err(error) => Entry::Fail(error.to_string()),
      Ok(value) => Entry::Return(Plain::new(self.vm, self.resolve(*value))?),
    };

    self.vm.tape.record(|| entry)?;

    result
  }

  pub fn redirect<T>(
    &mut self,
    output: impl Write + 'static,
    f: impl FnOnce(&mut Self) -> T,
  ) -> T {
    let guard =
      Guard::new(self, Box::new(output) as Box<dyn Write>, |scope, output| {
        mem::swap(&mut scope.vm.output, output);
      });

    f(guard.target)
  }

  pub(crate) fn replace(&mut self, handle: Handle, value: Value) {
    self.vm.store.roots[handle.index] = value;
  }

  pub fn replay(
    &mut self,
    entries: impl IntoIterator<Item = Entry>,
    target: Option<u64>,
  ) -> Result {
    self.vm.tape = Tape::Play(entries.into_iter().collect());

    self.vm.tracer = Some(Tracer::new(target));

    self.vm.meter();

    let mut result = Ok(());

    while let Tape::Play(entries) = &mut self.vm.tape
      && let Some(entry) = entries.pop_front()
    {
      self.vm.store.meter.progress = Progress::default();

      self.vm.expect_interrupt();

      result = self.play(entry);

      match &result {
        Err(Error::Interrupted { .. })
          if self.vm.store.meter.progress.is_over() =>
        {
          self.vm.tape.skip_interrupt();
        }
        Err(
          Error::Diverged { .. }
          | Error::Interrupted { .. }
          | Error::RecordingEnd { .. },
        ) => break,
        Err(Error::OutOfMemory { .. }) if self.vm.tape.end().is_some() => break,
        Err(_) | Ok(()) => {}
      }
    }

    result
  }

  pub(crate) fn resolve(&self, handle: Handle) -> Value {
    assert_eq!(
      handle.vm, self.vm.store.id,
      "handle belongs to a different VM"
    );

    self.vm.store.roots[handle.index]
  }

  pub fn rest(&mut self, list: Handle) -> Result<Handle<'scope>> {
    let (_, rest) = self.pair(list)?.context(error::EmptyList)?;

    Ok(self.push(rest))
  }

  pub fn root(&mut self, handle: Handle) -> Root {
    self.vm.store.root(self.resolve(handle))
  }

  pub fn run(&mut self, name: &str, source: &str) -> Result<Handle<'scope>> {
    self.evaluate(Context::Main, name, source)
  }

  pub fn scope<'inner, T>(
    &mut self,
    f: impl for<'a> FnOnce(&mut Scope<'a, 'inner>) -> T,
  ) -> T {
    self.vm.scope(f)
  }

  pub fn set(&mut self, object: Handle, name: &str, value: Handle) -> Result {
    let class = self.locate(object)?.class;

    let Member::Field { set, .. } = class.member(name)? else {
      return Err(
        error::NotAssignable {
          class: &class.name,
          name,
        }
        .build(),
      );
    };

    self
      .enter(&[object, value], |scope, arguments| {
        scope.host(|scope| set.call(scope, arguments))
      })
      .map(|_| ())
  }

  pub(crate) fn strings<'a>(
    &mut self,
    items: impl Iterator<Item = &'a str>,
  ) -> Result<Handle<'scope>> {
    let items = items.collect::<Vec<&str>>();

    let words = items
      .iter()
      .map(|item| Header::Pair.size() + Header::String(item.len()).size())
      .sum();

    self.vm.store.reserve(words)?;

    let items = items
      .into_iter()
      .map(|item| self.vm.store.heap.allocate(Object::String(item)))
      .collect::<Vec<Value>>();

    let list = self.vm.store.list(&items);

    Ok(self.push(list))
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

  pub fn variables(&self, call: &Call) -> Vec<Variable> {
    Inspector::new(&self.vm.frames, &self.vm.store).variables(&call.frame)
  }
}

impl Drop for Scope<'_, '_> {
  fn drop(&mut self) {
    self.vm.loans.truncate(self.loans);
    self.vm.store.roots.truncate(self.roots);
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
        let list = scope.list(&[]).unwrap();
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
      let list = scope.list(&[bar]).unwrap();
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

  #[cfg_attr(miri, ignore)]
  #[test]
  fn files() {
    Vm::new().scope(|scope| {
      let foo = scope.run("bar", "(fn () 1)").unwrap();

      assert_eq!(scope.file(foo), Some("bar"));

      let foo = scope.value(1).unwrap();

      assert_eq!(scope.file(foo), None);
    });
  }

  #[test]
  fn collections() {
    Vm::stress().scope(|scope| {
      let entries = (0..100)
        .map(|i| (scope.value(i % 90).unwrap(), scope.value(i).unwrap()))
        .collect::<Vec<(Handle, Handle)>>();

      let map = scope.map(&entries).unwrap();

      let entries = scope
        .entries(map)
        .unwrap()
        .into_iter()
        .map(|(key, value)| {
          (
            scope.extract::<i32>(key).unwrap(),
            scope.extract::<i32>(value).unwrap(),
          )
        })
        .collect::<Vec<(i32, i32)>>();

      assert_eq!(
        entries,
        (0..90)
          .map(|i| (i, if i < 10 { i + 90 } else { i }))
          .collect::<Vec<(i32, i32)>>()
      );

      let list = scope.value(vec![1, 2]).unwrap();

      let items = scope
        .items(list)
        .unwrap()
        .into_iter()
        .map(|item| scope.extract::<i32>(item).unwrap())
        .collect::<Vec<i32>>();

      assert_eq!(items, [1, 2]);
    });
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

      assert_eq!(scope.vm.store.roots.len(), 2);
      assert_eq!(scope.extract::<String>(foo).unwrap(), "foo");
      assert_eq!(scope.extract::<String>(bar).unwrap(), "bar");
    });

    assert_eq!(vm.store.roots, Vec::<Value>::new());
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

    vm.store.reserve(0).unwrap();

    assert!(vm.store.persistent.is_empty());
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
