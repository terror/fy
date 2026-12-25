use super::*;

pub(crate) type Arguments = (Vec<Value>, Vec<(NameId, Value)>);

pub(crate) struct Binder<'a> {
  shape: Option<&'a CallShape>,
  start: usize,
  store: &'a mut Store,
}

impl<'a> Binder<'a> {
  pub(crate) fn bind(&mut self, prototype: &Prototype) -> Result {
    if prototype.rest {
      let count = self.count();

      self.store.reserve(count * Header::Pair.size())?;
    }

    let (positional, labels) = self.gather()?;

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

    self.store.roots.truncate(self.start);
    self.store.roots.extend(slots);

    Ok(())
  }

  pub(crate) fn count(&self) -> usize {
    let values = &self.store.roots[self.start..];

    let Some(shape) = self.shape else {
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

  pub(crate) fn gather(&mut self) -> Result<Arguments> {
    let values = self.store.roots[self.start..].to_vec();

    let Some(shape) = self.shape else {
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

  pub(crate) fn new(
    store: &'a mut Store,
    start: usize,
    shape: Option<&'a CallShape>,
  ) -> Self {
    Self {
      shape,
      start,
      store,
    }
  }

  #[inline]
  pub(crate) fn positional(&mut self) -> Result {
    if self.shape.is_none_or(CallShape::is_simple) {
      return Ok(());
    }

    let (positional, labels) = self.gather()?;

    if let Some((name, _)) = labels.first() {
      return Err(
        error::UnexpectedLabel {
          name: self.store.name(*name),
        }
        .build(),
      );
    }

    self.store.roots.truncate(self.start);
    self.store.roots.extend(positional);

    Ok(())
  }
}
