use super::*;

impl Vm {
  pub(super) fn access(
    &mut self,
    object: Value,
    name: NameId,
  ) -> Result<Value> {
    if let Unpacked::Object(address) = object.unpack() {
      match self.heap.get(address) {
        Object::Instance { fields, structure } => {
          let structure = &self.structures[structure];

          let index = structure
            .fields
            .iter()
            .position(|field| *field == name)
            .context(error::UndefinedMember {
              class: &structure.name,
              name: self.name(name),
            })?;

          return Ok(fields[index]);
        }
        Object::Map(_) | Object::Trie { .. } => {
          let name = self.name(name);

          return self
            .map_get_text(object, name)?
            .context(error::MissingKey { key: name });
        }
        _ => {}
      }
    }

    if self.kind(object) != Kind::Host {
      return Err(
        error::NoFields {
          kind: self.kind(object),
          name: self.name(name),
        }
        .build(),
      );
    }

    let name = self.name(name).to_string();

    self.scope(|scope| {
      let object = scope.push(object);

      let value = scope.get(object, &name)?;

      Ok(scope.resolve(value))
    })
  }

  pub(super) fn assign_field(&mut self, name: NameId) -> Result {
    let object = self.pop();

    let value = self.pop();

    let name = self.name(name).to_string();

    if self.kind(object) != Kind::Host {
      return Err(
        error::Immutable {
          kind: self.kind(object),
          name,
        }
        .build(),
      );
    }

    self.scope(|scope| {
      let object = scope.push(object);

      let value = scope.push(value);

      scope.set(object, &name, value)
    })
  }

  pub(super) fn entry_words(
    &self,
    entries: &[MapEntry],
    start: usize,
  ) -> usize {
    entries
      .iter()
      .zip(&self.roots[start..])
      .map(|(entry, value)| match entry {
        MapEntry::Key(_) => 2,
        MapEntry::Spread => 2 * self.length(*value).unwrap_or_default(),
      })
      .sum()
  }

  fn extend(
    &self,
    values: &mut Vec<Value>,
    entries: &[MapEntry],
    start: usize,
  ) -> Result {
    for (entry, value) in entries.iter().zip(&self.roots[start..]) {
      match entry {
        MapEntry::Key(key) => {
          self.insert(values, self.constants[*key], *value)?;
        }
        MapEntry::Spread => {
          for entry in self.map_entries(*value)?.chunks(2) {
            self.insert(values, entry[0], entry[1])?;
          }
        }
      }
    }

    Ok(())
  }

  fn instance(&self, value: Value) -> (StructureId, Vec<Value>) {
    match self.heap.get(value.address()) {
      Object::Instance { fields, structure } => (structure, fields.to_vec()),
      _ => unreachable!("structs with fields are instances"),
    }
  }

  pub(crate) fn intrinsic(
    &mut self,
    intrinsic: Intrinsic,
    value: Value,
    other: Value,
  ) -> Result<Value> {
    Ok(match intrinsic {
      Intrinsic::Cons => {
        ensure! {
          other == Value::EMPTY_LIST || self.split(other).is_some(),
          error::UnexpectedKind {
            actual: self.kind(other),
            expected: Kind::List,
          },
        }

        self.heap.allocate(Object::Pair {
          first: value,
          rest: other,
        })
      }
      Intrinsic::Empty => Value::boolean(match self.string_value(value) {
        Some(text) => text.is_empty(),
        None if self.split(value).is_some() => false,
        None => self.length(value)? == 0,
      }),
      Intrinsic::First | Intrinsic::Rest => {
        let (first, rest) = match self.split(value) {
          Some(pair) => pair,
          None if value == Value::EMPTY_LIST => {
            return Err(error::EmptyList.build());
          }
          None => return Err(self.kind_error(Kind::List, value)),
        };

        if intrinsic == Intrinsic::First {
          first
        } else {
          rest
        }
      }
      Intrinsic::Get => {
        self
          .lookup(value, other)?
          .with_context(|| error::MissingKey {
            key: self.excerpt(other, false),
          })?
      }
      Intrinsic::Length => {
        let length = self.length(value)?;

        self.integer(i64::try_from(length).unwrap())
      }
      Intrinsic::Nil => Value::boolean(value == Value::NIL),
      Intrinsic::Not => Value::boolean(!value.is_truthy()),
    })
  }

  pub(super) fn is_instance(
    &self,
    value: Value,
    expected: StructureId,
  ) -> bool {
    match value.unpack() {
      Unpacked::Object(address) => matches!(
        self.heap.get(address),
        Object::Instance { structure, .. } if structure == expected
      ),
      Unpacked::Structure(structure) => {
        structure == expected && self.structures[structure].fields.is_empty()
      }
      _ => false,
    }
  }

  pub(crate) fn lookup(
    &self,
    collection: Value,
    key: Value,
  ) -> Result<Option<Value>> {
    if self.kind(collection) != Kind::List {
      return self.map_get(collection, key);
    }

    let Some(Number::Integer(index)) = self.number(key) else {
      return Err(self.kind_error(Kind::Integer, key));
    };

    let Ok(index) = usize::try_from(index) else {
      return Ok(None);
    };

    Ok(
      iter::successors(self.split(collection), |(_, rest)| self.split(*rest))
        .map(|(first, _)| first)
        .nth(index),
    )
  }

  pub(super) fn merge(
    &mut self,
    map: Value,
    entries: &[MapEntry],
    start: usize,
  ) -> Result<Value> {
    let words = 2 * self.length(map)? + self.entry_words(entries, start);

    if words <= Self::MAP_WORDS {
      let mut values = self.map_entries(map)?.into_owned();

      self.extend(&mut values, entries, start)?;

      return self.allocate_map(&values);
    }

    let target = self.roots.len();

    self.roots.push(map);

    for (index, entry) in entries.iter().enumerate() {
      let value = self.roots[start + index];

      match entry {
        MapEntry::Key(key) => {
          self.put_at(target, self.constants[*key], value)?;
        }
        MapEntry::Spread => {
          self.map_kind(value)?;

          if self.length(self.roots[target])? == 0 {
            self.roots[target] = value;
          } else {
            self.spread_at(target, value)?;
          }
        }
      }
    }

    Ok(self.pop())
  }

  fn put_at(&mut self, target: usize, key: Value, value: Value) -> Result {
    self.roots.extend([key, value]);

    self.reserve(Self::MAP_WORDS)?;

    let value = self.pop();
    let key = self.pop();

    self.roots[target] = self.map_put(self.roots[target], key, value)?;

    Ok(())
  }

  fn spread_at(&mut self, target: usize, map: Value) -> Result {
    let entries = self.map_entries(map)?.into_owned();

    let start = self.roots.len();

    self.roots.extend(entries);

    for index in (start..self.roots.len()).step_by(2) {
      self.put_at(target, self.roots[index], self.roots[index + 1])?;
    }

    self.roots.truncate(start);

    Ok(())
  }

  pub(super) fn with(&mut self, entries: &[MapEntry]) -> Result<Value> {
    let start = self.roots.len() - entries.len();

    let object = self.roots[start - 1];

    let words = match self.kind(object) {
      Kind::Map => 2 * self.length(object).unwrap_or_default(),
      Kind::Struct => match object.unpack() {
        Unpacked::Structure(_) => 0,
        _ => self.instance(object).1.len(),
      },
      kind => return Err(error::With { kind }.build()),
    };

    self.reserve(Self::MAP_WORDS + words + self.entry_words(entries, start))?;

    let object = self.roots[start - 1];

    let value = if self.kind(object) == Kind::Map {
      self.merge(object, entries, start)?
    } else {
      let mut changes = Vec::new();

      self.extend(&mut changes, entries, start)?;

      let (index, fields) = match object.unpack() {
        Unpacked::Structure(index) => (index, Vec::new()),
        _ => self.instance(object),
      };

      let mut fields = fields;

      let structure = &self.structures[index];

      for change in changes.chunks(2) {
        let field = structure
          .fields
          .iter()
          .position(|field| {
            Some(self.name(*field)) == self.string_value(change[0])
          })
          .with_context(|| error::UndefinedMember {
            class: &structure.name,
            name: self.excerpt(change[0], false),
          })?;

        fields[field] = change[1];
      }

      if fields.is_empty() {
        object
      } else {
        self.heap.allocate(Object::Instance {
          fields: &fields,
          structure: index,
        })
      }
    };

    self.roots.truncate(start - 1);

    Ok(value)
  }
}
