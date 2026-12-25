use super::*;

impl Vm {
  pub(crate) fn display(&self, value: Value, quoted: bool) -> String {
    let mut output = String::new();

    if self.write(value, quoted, &mut output).is_err() {
      output.push_str("...");
    }

    output
  }

  pub(crate) fn equal(&self, left: Value, right: Value) -> bool {
    if left == right && left.as_float().is_none() && left.as_object().is_none()
    {
      return true;
    }

    if let (Some(left), Some(right)) =
      (self.string_value(left), self.string_value(right))
    {
      return left == right;
    }

    let mut pending = vec![(left, right)];

    while let Some((left, right)) = pending.pop() {
      if let (Some(left), Some(right)) = (self.number(left), self.number(right))
      {
        if left.compare(right) == Some(Ordering::Equal) {
          continue;
        }

        return false;
      }

      if left == right {
        continue;
      }

      let (Some(a), Some(b)) = (left.as_object(), right.as_object()) else {
        return false;
      };

      match (self.heap.get(a), self.heap.get(b)) {
        (
          Object::Instance {
            fields: left,
            structure: a,
          },
          Object::Instance {
            fields: right,
            structure: b,
          },
        ) if a == b => {
          pending.extend(left.iter().copied().zip(right.iter().copied()));
        }
        (
          Object::Map(_) | Object::Trie { .. },
          Object::Map(_) | Object::Trie { .. },
        ) if self.length(left).unwrap() == self.length(right).unwrap() => {
          for entry in self.map_entries(left).unwrap().chunks(2) {
            let Some(value) = self.map_get(right, entry[0]).unwrap() else {
              return false;
            };

            pending.push((entry[1], value));
          }
        }
        (
          Object::Pair { first: a, rest: b },
          Object::Pair { first: c, rest: d },
        ) => pending.extend([(b, d), (a, c)]),
        (
          Object::Place { name: a, parent: b },
          Object::Place { name: c, parent: d },
        ) if a == c => pending.push((b, d)),
        (Object::String(left), Object::String(right)) if left == right => {}
        _ => return false,
      }
    }

    true
  }

  pub(crate) fn insert(
    &self,
    entries: &mut Vec<Value>,
    key: Value,
    value: Value,
  ) {
    match entries
      .chunks_mut(2)
      .find(|entry| self.equal(entry[0], key))
    {
      Some(entry) => entry[1] = value,
      None => entries.extend([key, value]),
    }
  }

  pub(crate) fn integer(&mut self, value: i64) -> Value {
    if let Some(value) = Value::integer(value) {
      return value;
    }

    self.collect(Header::Integer.size());

    self.heap.allocate(Object::Integer(value))
  }

  fn is_label(text: &str) -> bool {
    fy_syntax::parse("", &format!("(f {text}: 1)")).is_ok_and(|module| {
      matches!(
        &module.data[0].kind,
        DatumKind::Form(items) if items.len() == 2
          && matches!(
            &items[1].kind,
            DatumKind::Pair { key: Key::Symbol(name), .. } if name == text
          )
      )
    })
  }

  pub(crate) fn items(&self, list: Value) -> Result<Vec<Value>> {
    let mut items = Vec::new();

    let mut rest = list;

    while let Some((first, next)) = self.split(rest) {
      items.push(first);
      rest = next;
    }

    if rest == Value::EMPTY_LIST {
      Ok(items)
    } else {
      Err(self.kind_error(Kind::List, list))
    }
  }

  pub(crate) fn join(
    &self,
    values: &[Value],
    separator: &str,
  ) -> Result<String> {
    let mut output = String::new();

    for (i, value) in values.iter().enumerate() {
      if i > 0 {
        output.push_str(separator);
      }

      self.write(*value, false, &mut output)?;
    }

    Ok(output)
  }
  pub(crate) fn kind(&self, value: Value) -> Kind {
    match value.unpack() {
      Unpacked::Accessor(_) | Unpacked::Function(_) => Kind::Function,
      Unpacked::Boolean(_) => Kind::Boolean,
      Unpacked::EmptyList => Kind::List,
      Unpacked::Float(_) => Kind::Float,
      Unpacked::Integer(_) => Kind::Integer,
      Unpacked::Nil => Kind::Nil,
      Unpacked::Object(address) => match self.heap.header(address) {
        Header::Cell { .. }
        | Header::Entry
        | Header::Forward(_)
        | Header::Node { .. } => {
          unreachable!("internal objects are never values")
        }
        Header::Closure { .. } => Kind::Function,
        Header::Instance { .. } => Kind::Struct,
        Header::Integer => Kind::Integer,
        Header::Map(_) | Header::Trie => Kind::Map,
        Header::Pair => Kind::List,
        Header::Place => Kind::Host,
        Header::String(_) => Kind::String,
      },
      Unpacked::Slot(_) => Kind::Host,
      Unpacked::Structure(index) => {
        if self.structures[index].fields.is_empty() {
          Kind::Struct
        } else {
          Kind::Function
        }
      }
      Unpacked::Symbol(_) => Kind::Symbol,
      Unpacked::Undefined => unreachable!("undefined is never a value"),
    }
  }
  pub(crate) fn kind_error(&self, expected: Kind, value: Value) -> Error {
    error::UnexpectedKind {
      actual: self.kind(value),
      expected,
    }
    .build()
  }
  pub(crate) fn length(&self, value: Value) -> Result<usize> {
    if value == Value::EMPTY_LIST {
      return Ok(0);
    }

    if let Unpacked::Object(address) = value.unpack() {
      match self.heap.get(address) {
        Object::Map(entries) => return Ok(entries.len() / 2),
        Object::Trie { length, .. } => return Ok(length),
        Object::Pair { .. } => {
          let mut length = 0;

          let mut rest = value;

          while let Some((_, next)) = self.split(rest) {
            length += 1;
            rest = next;
          }

          return Ok(length);
        }
        Object::String(string) => return Ok(string.chars().count()),
        _ => {}
      }
    }

    Err(self.kind_error(Kind::List, value))
  }

  pub(crate) fn list(&mut self, items: &[Value]) -> Value {
    items.iter().rev().fold(Value::EMPTY_LIST, |rest, first| {
      self.heap.allocate(Object::Pair {
        first: *first,
        rest,
      })
    })
  }

  pub(crate) fn literal(&mut self, literal: &Literal) -> Value {
    match literal {
      Literal::Accessor(name) => Value::accessor(*name),
      Literal::Boolean(value) => Value::boolean(*value),
      Literal::Float(value) => Value::float(*value),
      Literal::Integer(value) => self.integer(*value),
      Literal::List(items) => {
        let start = self.roots.len();

        for item in items {
          let value = self.literal(item);
          self.roots.push(value);
        }

        self.collect(items.len() * Header::Pair.size());

        let items = self.roots.split_off(start);

        self.list(&items)
      }
      Literal::Map(entries) => {
        let start = self.roots.len();

        for (key, value) in entries {
          let key = self.literal(key);
          self.roots.push(key);
          let value = self.literal(value);
          self.roots.push(value);
        }

        self.collect(1 + 2 * entries.len());

        let values = self.roots.split_off(start);

        self.allocate_map(&values)
      }
      Literal::Nil => Value::NIL,
      Literal::String(text) => self.string(text),
      Literal::Structure(index) => Value::structure(*index),
      Literal::Symbol(name) => Value::symbol(*name),
    }
  }

  pub(crate) fn matched_items(&self, list: Value) -> Result<Vec<Value>> {
    ensure! {
      self.kind(list) == Kind::List,
      error::NoMatch { value: self.display(list, true) },
    }

    self.items(list)
  }

  pub(crate) fn number(&self, value: Value) -> Option<Number> {
    match value.unpack() {
      Unpacked::Float(value) => Some(Number::Float(value)),
      Unpacked::Integer(value) => Some(Number::Integer(value)),
      Unpacked::Object(address)
        if let Object::Integer(value) = self.heap.get(address) =>
      {
        Some(Number::Integer(value))
      }
      _ => None,
    }
  }

  fn pieces(&self, value: Value, quoted: bool, pieces: &mut Vec<Piece>) {
    if let Some(number) = self.number(value) {
      pieces.push(Piece::Word(number.to_string()));
      return;
    }

    match value.unpack() {
      Unpacked::Accessor(name) => {
        pieces.push(Piece::Word(format!(".{}", self.name(name))));
      }
      Unpacked::Boolean(value) => pieces.push(Piece::Word(value.to_string())),
      Unpacked::EmptyList => pieces.push(Piece::Text("[]")),
      Unpacked::Float(_) | Unpacked::Integer(_) => {
        unreachable!("numbers are displayed first")
      }
      Unpacked::Function(index) => {
        pieces.push(Piece::Word(format!("<{}>", self.functions[index].0)));
      }
      Unpacked::Nil => pieces.push(Piece::Text("nil")),
      Unpacked::Object(address) => match self.heap.get(address) {
        Object::Cell(_)
        | Object::Entry { .. }
        | Object::Integer(_)
        | Object::Node { .. } => {
          unreachable!("internal objects aren't displayed, numbers come first")
        }
        Object::Closure { prototype, .. } => {
          let name = &self.prototypes[prototype].name;

          pieces.push(Piece::Word(format!(
            "<{}>",
            if name.is_empty() { "fn" } else { name }
          )));
        }
        Object::Instance { fields, structure } => {
          let structure = &self.structures[structure];

          pieces.push(Piece::Word(format!("({}", structure.name)));

          for (index, (value, field)) in
            fields.iter().zip(structure.fields.iter()).enumerate()
          {
            pieces.push(Piece::Text(" "));

            if index >= structure.positional {
              pieces.push(Piece::Word(format!("{}: ", self.name(*field))));
            }

            pieces.push(Piece::Value {
              quoted: true,
              value: *value,
            });
          }

          pieces.push(Piece::Text(")"));
        }
        Object::Map(_) | Object::Trie { .. } => {
          let entries = self.map_entries(value).unwrap();

          pieces.push(Piece::Text("{"));

          for (index, entry) in entries.chunks(2).enumerate() {
            if index > 0 {
              pieces.push(Piece::Text(" "));
            }

            match self.string_value(entry[0]) {
              Some(key) if Self::is_label(key) => {
                pieces.push(Piece::Word(key.into()));
              }
              _ => pieces.push(Piece::Value {
                quoted: true,
                value: entry[0],
              }),
            }

            pieces.push(Piece::Text(": "));

            pieces.push(Piece::Value {
              quoted: true,
              value: entry[1],
            });
          }

          pieces.push(Piece::Text("}"));
        }
        Object::Pair { .. } => {
          pieces.push(Piece::Text("["));

          let mut rest = value;

          while let Some((first, next)) = self.split(rest) {
            pieces.push(Piece::Value {
              quoted: true,
              value: first,
            });

            if next != Value::EMPTY_LIST {
              pieces.push(Piece::Text(" "));
            }

            rest = next;
          }

          pieces.push(Piece::Text("]"));
        }
        Object::Place { name, parent } => {
          pieces.push(Piece::Value {
            quoted: true,
            value: parent,
          });

          pieces.push(Piece::Word(format!(".{}", self.name(name))));
        }
        Object::String(text) => pieces.push(Piece::Word(if quoted {
          Self::quote(text)
        } else {
          text.into()
        })),
      },
      Unpacked::Slot(name) | Unpacked::Symbol(name) => {
        pieces.push(Piece::Word(self.name(name).into()));
      }
      Unpacked::Structure(index) => {
        pieces.push(Piece::Word(self.structures[index].name.clone()));
      }
      Unpacked::Undefined => unreachable!("undefined is never a value"),
    }
  }

  fn quote(text: &str) -> String {
    let mut quoted = String::from("\"");

    for c in text.chars() {
      match c {
        '\n' => quoted.push_str("\\n"),
        '\r' => quoted.push_str("\\r"),
        '\t' => quoted.push_str("\\t"),
        '"' | '\\' | '{' => quoted.extend(['\\', c]),
        _ => quoted.push(c),
      }
    }

    quoted.push('"');

    quoted
  }

  pub(crate) fn sort(
    &mut self,
    mut entries: Vec<(Value, Value)>,
  ) -> Result<Vec<(Value, Value)>> {
    if entries.len() < 2 {
      return Ok(entries);
    }

    let right = entries.split_off(entries.len() / 2);

    let mut merged = Vec::with_capacity(entries.len() + right.len());

    let mut left = self.sort(entries)?.into_iter().peekable();
    let mut right = self.sort(right)?.into_iter().peekable();

    while let (Some(a), Some(b)) = (left.peek(), right.peek()) {
      let entry = if self.binary(Operator::Less, b.0, a.0)? == Value::TRUE {
        right.next()
      } else {
        left.next()
      };

      merged.extend(entry);
    }

    merged.extend(left);
    merged.extend(right);

    Ok(merged)
  }

  pub(crate) fn split(&self, list: Value) -> Option<(Value, Value)> {
    self.heap.pair(list.as_object()?)
  }

  pub(crate) fn string(&mut self, text: &str) -> Value {
    self.collect(Header::String(text.len()).size());

    self.heap.allocate(Object::String(text))
  }

  pub(crate) fn string_value(&self, value: Value) -> Option<&str> {
    if let Unpacked::Object(address) = value.unpack()
      && let Object::String(text) = self.heap.get(address)
    {
      Some(text)
    } else {
      None
    }
  }

  fn write(&self, value: Value, quoted: bool, output: &mut String) -> Result {
    let limit = self.memory.saturating_mul(size_of::<u64>());

    let mut pieces = vec![Piece::Value { quoted, value }];

    while let Some(piece) = pieces.pop() {
      match piece {
        Piece::Text(text) => output.push_str(text),
        Piece::Value { quoted, value } => {
          let mut inner = Vec::new();

          self.pieces(value, quoted, &mut inner);

          pieces.extend(inner.into_iter().rev());
        }
        Piece::Word(word) => output.push_str(&word),
      }

      ensure!(output.len() <= limit, error::OutOfMemory);
    }

    Ok(())
  }
}
