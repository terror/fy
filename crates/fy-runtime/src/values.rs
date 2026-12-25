use super::*;

impl Vm {
  const MAX_NESTING: usize = 64;
  const MAX_TEXT: usize = 200;
  pub(crate) const TEXT_STEP: usize = 64;

  pub(crate) fn display(&self, value: Value, quoted: bool) -> String {
    let mut output = String::new();

    let result = self
      .meter
      .unmetered(|| self.write(value, quoted, self.text_limit(), &mut output));

    if result.is_err() {
      output.push_str("...");
    }

    output
  }

  pub(crate) fn equal(&self, left: Value, right: Value) -> Result<bool> {
    self.equal_nested(left, right, 0)
  }

  pub(crate) fn equal_nested(
    &self,
    left: Value,
    right: Value,
    depth: usize,
  ) -> Result<bool> {
    let (Some(a), Some(b)) = (left.as_object(), right.as_object()) else {
      return Ok(self.equal_scalars(left, right));
    };

    if let (Object::String(left), Object::String(right)) =
      (self.heap.get(a), self.heap.get(b))
    {
      return Ok(left == right);
    }

    let mut pending = vec![(left, right)];

    while let Some((left, right)) = pending.pop() {
      self.meter.work(1)?;

      let (Some(a), Some(b)) = (left.as_object(), right.as_object()) else {
        if self.equal_scalars(left, right) {
          continue;
        }

        return Ok(false);
      };

      if a == b {
        continue;
      }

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
        (Object::Integer(left), Object::Integer(right)) if left == right => {}
        (
          Object::Map(_) | Object::Trie { .. },
          Object::Map(_) | Object::Trie { .. },
        ) if self.length(left)? == self.length(right)? => {
          ensure!(depth < Self::MAX_NESTING, error::Recursion);

          for entry in self.map_entries(left)?.chunks(2) {
            let Some(value) = self.map_find(right, entry[0], depth + 1)? else {
              return Ok(false);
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
        (Object::String(left), Object::String(right)) => {
          self.meter.work(left.len() / Self::TEXT_STEP)?;

          if left != right {
            return Ok(false);
          }
        }
        _ => return Ok(false),
      }
    }

    Ok(true)
  }

  fn equal_scalars(&self, left: Value, right: Value) -> bool {
    match (self.number(left), self.number(right)) {
      (Some(left), Some(right)) => left.compare(right) == Some(Ordering::Equal),
      _ => left == right,
    }
  }

  pub(crate) fn excerpt(&self, value: Value, quoted: bool) -> String {
    let mut output = String::new();

    let result = self
      .meter
      .unmetered(|| self.write(value, quoted, Self::MAX_TEXT, &mut output));

    if result.is_err() {
      output.truncate(output.floor_char_boundary(Self::MAX_TEXT));
      output.push_str("...");
    }

    output
  }

  pub(crate) fn insert(
    &self,
    entries: &mut Vec<Value>,
    key: Value,
    value: Value,
  ) -> Result {
    let keys = entries.iter().copied().step_by(2);

    match Self::position(keys, |other| self.equal(other, key))? {
      Some(index) => entries[2 * index + 1] = value,
      None => entries.extend([key, value]),
    }

    Ok(())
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

      self.write(*value, false, self.text_limit(), &mut output)?;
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

        self.allocate_map(&values).unwrap()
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
      error::NoMatch { value: self.excerpt(list, true) },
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
          let (first, rest) = self.split(value).unwrap();

          pieces.extend([
            Piece::Text("["),
            Piece::Value {
              quoted: true,
              value: first,
            },
            Piece::Rest(rest),
          ]);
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

  pub(crate) fn position(
    values: impl IntoIterator<Item = Value>,
    matches: impl Fn(Value) -> Result<bool>,
  ) -> Result<Option<usize>> {
    for (index, value) in values.into_iter().enumerate() {
      if matches(value)? {
        return Ok(Some(index));
      }
    }

    Ok(None)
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
      self.meter.work(1)?;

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

  fn text_limit(&self) -> usize {
    self.memory.saturating_mul(size_of::<u64>())
  }

  fn write(
    &self,
    value: Value,
    quoted: bool,
    limit: usize,
    output: &mut String,
  ) -> Result {
    let mut pieces = vec![Piece::Value { quoted, value }];

    while let Some(piece) = pieces.pop() {
      self.meter.work(1)?;

      match piece {
        Piece::Rest(list) => match self.split(list) {
          None => output.push(']'),
          Some((value, rest)) => pieces.extend([
            Piece::Rest(rest),
            Piece::Value {
              quoted: true,
              value,
            },
            Piece::Text(" "),
          ]),
        },
        Piece::Text(text) => output.push_str(text),
        Piece::Value { quoted, value } => {
          let start = pieces.len();

          self.pieces(value, quoted, &mut pieces);

          pieces[start..].reverse();
        }
        Piece::Word(word) => output.push_str(&word),
      }

      ensure!(output.len() <= limit, error::OutOfMemory);
    }

    Ok(())
  }
}
