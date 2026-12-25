use super::*;

impl Vm {
  pub(crate) fn apply(&mut self, start: usize) -> Result {
    if self.depth == 0 {
      self.store.meter.work.set(0);
    }

    let result = match self.prepare(start, None, None) {
      Ok(Some(frame)) => self.run(frame),
      Ok(None) => Ok(()),
      Err(error) => Err(error),
    };

    if result.is_err() {
      self.store.roots.truncate(start - 1);
    }

    result
  }

  fn bind(
    &mut self,
    prototype: &Prototype,
    start: usize,
    shape: Option<&CallShape>,
  ) -> Result {
    if prototype.rest {
      let count = self.count(start, shape);

      self.store.reserve(count * Header::Pair.size())?;
    }

    let (positional, labels) = self.gather(start, shape)?;

    let count = positional.len();

    let expected = prototype.positional;

    if count > expected && !prototype.rest {
      return Err(
        error::Arguments {
          actual: count,
          expected,
        }
        .build(),
      );
    }

    let mut slots = positional
      .iter()
      .copied()
      .take(expected)
      .chain(iter::repeat(Value::UNDEFINED))
      .take(expected)
      .collect::<Vec<Value>>();

    if prototype.rest {
      let rest = self
        .store
        .list(positional.get(expected..).unwrap_or_default());

      slots.push(rest);
    }

    let first = slots.len();

    slots.resize(first + prototype.labels.len(), Value::UNDEFINED);

    for (name, value) in labels {
      let slot = prototype
        .labels
        .iter()
        .position(|(label, _)| *label == name)
        .map(|index| first + index)
        .or_else(|| prototype.names.iter().position(|label| *label == name))
        .with_context(|| error::UnknownLabel {
          function: &prototype.name,
          name: self.store.name(name),
        })?;

      ensure! {
        slots[slot] == Value::UNDEFINED,
        error::DuplicateLabel { name: self.store.name(name) },
      }

      slots[slot] = value;
    }

    if let Some(index) = slots[..expected]
      .iter()
      .position(|value| *value == Value::UNDEFINED)
    {
      return Err(match prototype.names.get(index) {
        Some(name) if count == 0 => error::MissingLabel {
          name: self.store.name(*name),
        }
        .build(),
        _ if prototype.rest => error::ArgumentsMinimum {
          actual: count,
          expected,
        }
        .build(),
        _ => error::Arguments {
          actual: count,
          expected,
        }
        .build(),
      });
    }

    for ((name, required), value) in
      prototype.labels.iter().zip(&slots[first..])
    {
      ensure! {
        !required || *value != Value::UNDEFINED,
        error::MissingLabel { name: self.store.name(*name) },
      }
    }

    self.store.roots.truncate(start);
    self.store.roots.extend(slots);

    Ok(())
  }

  pub(super) fn count(&self, start: usize, shape: Option<&CallShape>) -> usize {
    let values = &self.store.roots[start..];

    let Some(shape) = shape else {
      return values.len();
    };

    values
      .iter()
      .zip(&shape.arguments)
      .map(|(value, argument)| match argument {
        Argument::Spread => self.store.length(*value).unwrap_or_default(),
        Argument::Label(_) | Argument::Positional => 1,
      })
      .sum()
  }

  fn enter(
    &mut self,
    index: PrototypeId,
    start: usize,
    shape: Option<&CallShape>,
    base: Option<usize>,
  ) -> Result<Option<Frame>> {
    self.burn()?;

    ensure! {
      self.frames.len() < Self::MAX_FRAMES
        && self.store.roots.len() < Self::MAX_ROOTS,
      error::Recursion,
    }

    let prototype = &self.store.prototypes[index];

    let locals = prototype.locals;

    let count = self.store.roots.len() - start;

    if shape.is_some_and(|shape| !shape.is_simple())
      || prototype.rest
      || !prototype.labels.is_empty()
      || count != prototype.positional
    {
      let prototype = prototype.clone();

      self.bind(&prototype, start, shape)?;
    }

    let base = if let Some(base) = base {
      let end = self.store.roots.len();

      self.store.roots.copy_within(start - 1..end, base - 1);
      self.store.roots.truncate(base + end - start);

      base
    } else {
      start
    };

    if self.monitor.is_some() {
      self.store.inputs.save(base, &self.store.roots[base..]);
    }

    self.store.roots.resize(base + locals, Value::NIL);

    Ok(Some(Frame {
      base,
      position: Address::FIRST,
      prototype: index,
    }))
  }

  pub(crate) fn execute(
    &mut self,
    prototype: PrototypeId,
    places: &[Place],
  ) -> Result {
    self.store.collect(1);

    let closure = self.store.heap.allocate(Object::Closure {
      captures: &[],
      prototype,
    });

    self.store.roots.push(closure);

    let start = self.store.roots.len();

    for place in places {
      self.store.roots.push(self.read(*place));
    }

    self.apply(start)
  }

  pub(super) fn gather(
    &mut self,
    start: usize,
    shape: Option<&CallShape>,
  ) -> Result<Arguments> {
    let values = self.store.roots[start..].to_vec();

    let Some(shape) = shape else {
      return Ok((values, Vec::new()));
    };

    let mut positional = Vec::new();

    let mut labels = Vec::<(NameId, Value)>::new();

    for (value, argument) in values.into_iter().zip(&shape.arguments) {
      match argument {
        Argument::Label(name) => labels.push((*name, value)),
        Argument::Positional => positional.push(value),
        Argument::Spread => match self.store.kind(value) {
          Kind::List => positional.extend(self.store.items(value)?),
          Kind::Map => {
            for entry in self.store.map_entries(value)?.into_owned().chunks(2) {
              let name = self
                .store
                .string_value(entry[0])
                .map(str::to_string)
                .with_context(|| error::UnexpectedKind {
                  actual: self.store.kind(entry[0]),
                  expected: Kind::String,
                })?;

              labels.push((self.store.intern(&name), entry[1]));
            }
          }
          kind => return Err(error::Spread { kind }.build()),
        },
      }
    }

    Ok((positional, labels))
  }

  pub(super) fn invoke(
    &mut self,
    shape: &CallShape,
    base: Option<usize>,
  ) -> Result<Option<Frame>> {
    let start = self.store.roots.len() - shape.arguments.len();

    let name = shape.name.unwrap();

    let receiver = self.store.roots[start - 1];

    if self.store.kind(receiver) == Kind::Host {
      self.positional(start, Some(shape))?;
      self.invoke_host(start, name, false)?;
      return Ok(None);
    }

    self.store.roots[start - 1] = self.access(receiver, name)?;

    self.prepare(start, Some(shape), base)
  }

  fn invoke_host(
    &mut self,
    start: usize,
    name: NameId,
    accessor: bool,
  ) -> Result {
    let name = self.store.name(name).to_string();

    let value = self.scope(|scope| {
      let handles = scope.handles(start - 1);

      let (object, arguments) = handles.split_first().unwrap();

      let value = if accessor
        && arguments.is_empty()
        && !scope.is_method(*object, &name)?
      {
        scope.get(*object, &name)?
      } else {
        scope.invoke(*object, &name, arguments)?
      };

      Ok(scope.resolve(value))
    })?;

    self.store.roots.truncate(start - 1);
    self.store.roots.push(value);

    Ok(())
  }

  fn positional(&mut self, start: usize, shape: Option<&CallShape>) -> Result {
    if shape.is_none_or(CallShape::is_simple) {
      return Ok(());
    }

    let (positional, labels) = self.gather(start, shape)?;

    if let Some((name, _)) = labels.first() {
      return Err(
        error::UnexpectedLabel {
          name: self.store.name(*name),
        }
        .build(),
      );
    }

    self.store.roots.truncate(start);
    self.store.roots.extend(positional);

    Ok(())
  }

  #[expect(clippy::inline_always)]
  #[inline(always)]
  pub(super) fn prepare(
    &mut self,
    start: usize,
    shape: Option<&CallShape>,
    base: Option<usize>,
  ) -> Result<Option<Frame>> {
    let function = self.store.roots[start - 1];

    match function.unpack() {
      Unpacked::Accessor(name) => {
        self.positional(start, shape)?;

        let count = self.store.roots.len() - start;

        ensure! {
          count > 0,
          error::ArgumentsMinimum { actual: count, expected: 1usize },
        }

        self.store.roots.remove(start - 1);

        let receiver = self.store.roots[start - 1];

        if self.store.kind(receiver) == Kind::Host {
          self.invoke_host(start, name, true)?;
          return Ok(None);
        }

        self.store.roots[start - 1] = self.access(receiver, name)?;

        if count == 1 {
          Ok(None)
        } else {
          self.prepare(start, None, base)
        }
      }
      Unpacked::Function(index) => {
        self.positional(start, shape)?;

        let native = self.store.functions[index].1.clone();

        let value = self.scope(|scope| {
          let arguments = scope.handles(start);

          let value = native.call(scope, &arguments)?;

          Ok(scope.resolve(value))
        })?;

        self.store.roots.truncate(start - 1);
        self.store.roots.push(value);

        Ok(None)
      }
      Unpacked::Object(address)
        if let Object::Closure { prototype, .. } =
          self.store.heap.get(address) =>
      {
        self.enter(prototype, start, shape, base)
      }
      Unpacked::Structure(index) => {
        let structure = &self.store.structures[index];

        ensure! {
          !structure.fields.is_empty(),
          error::NoConstructor { name: &structure.name },
        }

        self.enter(structure.constructor.unwrap(), start, shape, base)
      }
      _ => Err(self.store.kind_error(Kind::Function, function)),
    }
  }
}
