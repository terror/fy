use super::*;

pub(crate) struct Store {
  pub(crate) constants: Table<ConstantId, Value>,
  pub(crate) functions: Table<FunctionId, (String, Native)>,
  pub(crate) globals: Table<GlobalId, Value>,
  pub(crate) hasher: RandomState,
  pub(crate) heap: Heap,
  pub(crate) id: u64,
  pub(crate) inputs: Inputs,
  pub(crate) interned: usize,
  pub(crate) memory: usize,
  pub(crate) meter: Meter,
  pub(crate) names: IndexSet<String>,
  pub(crate) persistent: Vec<Weak<Cell<Value>>>,
  pub(crate) prototypes: Table<PrototypeId, Rc<Prototype>>,
  pub(crate) roots: Vec<Value>,
  pub(crate) structures: Table<StructureId, Structure>,
}

impl Store {
  const FLAT_WORDS: usize = 32;

  const HASH_BUDGET: usize = 128;

  const LEVEL_BITS: u32 = 5;

  pub(crate) const MAP_WORDS: usize = 128;

  const MAX_NESTING: usize = 64;

  const MAX_TEXT: usize = 200;

  pub(crate) const TEXT_STEP: usize = 64;

  pub(crate) fn access(&self, object: Value, name: NameId) -> Result<Value> {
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

    Err(
      error::NoFields {
        kind: self.kind(object),
        name: self.name(name),
      }
      .build(),
    )
  }

  pub(crate) fn allocate_map(&mut self, entries: &[Value]) -> Result<Value> {
    if entries.len() <= Self::FLAT_WORDS {
      return Ok(self.heap.allocate(Object::Map(entries)));
    }

    let empty = self.heap.allocate(Object::Node {
      bitmap: 0,
      children: &[],
    });

    let map = self.heap.allocate(Object::Trie {
      length: 0,
      next: 0,
      root: empty,
    });

    entries
      .chunks(2)
      .try_fold(map, |map, entry| self.map_put(map, entry[0], entry[1]))
  }

  pub(crate) fn binary(
    &mut self,
    operator: Operator,
    left: Value,
    right: Value,
  ) -> Result<Value> {
    match Self::fast(operator, left, right) {
      Some(value) => Ok(value),
      None => self.binary_slow(operator, left, right),
    }
  }

  pub(crate) fn binary_slow(
    &mut self,
    operator: Operator,
    left: Value,
    right: Value,
  ) -> Result<Value> {
    if matches!(operator, Operator::Quotient | Operator::Remainder) {
      let operand = |value| match self.number(value) {
        Some(Number::Integer(value)) => Ok(value),
        _ => Err(self.kind_error(Kind::Integer, value)),
      };

      let (left, right) = (operand(left)?, operand(right)?);

      ensure!(right != 0, error::DivisionByZero);

      let value = if operator == Operator::Quotient {
        left.checked_div_euclid(right).context(error::Overflow)?
      } else {
        left.checked_rem_euclid(right).unwrap_or_default()
      };

      return Ok(self.integer(value));
    }

    if operator == Operator::Equal {
      return Ok(Value::boolean(self.equal(left, right)?));
    }

    let compares = matches!(
      operator,
      Operator::Greater
        | Operator::GreaterOrEqual
        | Operator::Less
        | Operator::LessOrEqual
    );

    if compares
      && let (Some(left), Some(right)) =
        (self.string_value(left), self.string_value(right))
    {
      return Ok(Value::boolean(Self::matches(
        operator,
        Some(left.cmp(right)),
      )));
    }

    let operand = |value| {
      self.number(value).with_context(|| error::UnexpectedKind {
        actual: self.kind(value),
        expected: Kind::Number,
      })
    };

    let (left, right) = (operand(left)?, operand(right)?);

    if compares {
      return Ok(Value::boolean(Self::matches(operator, left.compare(right))));
    }

    if operator == Operator::Divide {
      ensure! {
        right.to_float() != 0.0,
        error::DivisionByZero,
      }

      return Ok(Value::float(left.to_float() / right.to_float()));
    }

    if let (Number::Integer(left), Number::Integer(right)) = (left, right) {
      let value = match operator {
        Operator::Add => left.checked_add(right),
        Operator::Multiply => left.checked_mul(right),
        _ => left.checked_sub(right),
      }
      .context(error::Overflow)?;

      return Ok(self.integer(value));
    }

    let (left, right) = (left.to_float(), right.to_float());

    Ok(Value::float(match operator {
      Operator::Add => left + right,
      Operator::Multiply => left * right,
      _ => left - right,
    }))
  }

  pub(crate) fn captured(&self, frame: &Frame, capture: CaptureId) -> Value {
    self.captured_by(self.roots[frame.base - 1], capture)
  }

  fn captured_by(&self, closure: Value, capture: CaptureId) -> Value {
    match self.heap.get(closure.address()) {
      Object::Closure { captures, .. } => captures[capture.index()],
      _ => unreachable!("functions that capture are closures"),
    }
  }

  pub(crate) fn captures(
    &self,
    prototype: &Prototype,
    closure: Value,
    locals: &[Value],
  ) -> Vec<Value> {
    prototype
      .captures
      .iter()
      .map(|capture| match capture {
        Capture::Capture(index) => self.captured_by(closure, *index),
        Capture::Slot(slot) => locals[slot.index()],
      })
      .collect()
  }

  pub(crate) fn cell(&self, cell: Value) -> Value {
    match self.heap.get(cell.address()) {
      Object::Cell(value) => value,
      _ => unreachable!("boxed variables are stored in cells"),
    }
  }

  pub(crate) fn closure(
    &mut self,
    frame: &Frame,
    id: PrototypeId,
  ) -> Result<Value> {
    let prototype = self.prototypes[id].clone();

    let count = prototype.captures.len();

    self.reserve(1 + count)?;

    let (closure, locals) = self.roots[frame.base - 1..].split_first().unwrap();

    let captures = self.captures(&prototype, *closure, locals);

    Ok(self.heap.allocate(Object::Closure {
      captures: &captures,
      prototype: id,
    }))
  }

  pub(crate) fn collect(&mut self, words: usize) {
    if !self.heap.is_full(words) {
      return;
    }

    self.sweep(self.heap.next(), words);
  }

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

  fn entry(&self, entry: Value) -> (Value, Value) {
    match self.heap.get(entry.address()) {
      Object::Entry { key, value, .. } => (key, value),
      object => unreachable!("{object:?} is not an entry"),
    }
  }

  fn entry_position(
    &self,
    entries: &[Value],
    key: Value,
  ) -> Result<Option<usize>> {
    let keys = entries.iter().map(|entry| self.entry(*entry).0);

    Self::position(keys, |other| self.equal(other, key))
  }

  pub(crate) fn entry_words(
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

  #[inline]
  pub(crate) fn fast(
    operator: Operator,
    left: Value,
    right: Value,
  ) -> Option<Value> {
    if let (Some(a), Some(b)) = (left.as_integer(), right.as_integer()) {
      return match operator {
        Operator::Add => Value::integer(a + b),
        Operator::Equal => Some(Value::boolean(a == b)),
        Operator::Greater => Some(Value::boolean(a > b)),
        Operator::GreaterOrEqual => Some(Value::boolean(a >= b)),
        Operator::Less => Some(Value::boolean(a < b)),
        Operator::LessOrEqual => Some(Value::boolean(a <= b)),
        Operator::Multiply => Value::integer(a.checked_mul(b)?),
        Operator::Quotient if b > 0 => Value::integer(a.div_euclid(b)),
        Operator::Remainder if b > 0 => Value::integer(a.rem_euclid(b)),
        Operator::Subtract => Value::integer(a - b),
        Operator::Divide | Operator::Quotient | Operator::Remainder => None,
      };
    }

    let (a, b) = (left.as_float()?, right.as_float()?);

    match operator {
      Operator::Add => Some(Value::float(a + b)),
      Operator::Greater => Some(Value::boolean(a > b)),
      Operator::GreaterOrEqual => Some(Value::boolean(a >= b)),
      Operator::Less => Some(Value::boolean(a < b)),
      Operator::LessOrEqual => Some(Value::boolean(a <= b)),
      Operator::Multiply => Some(Value::float(a * b)),
      Operator::Subtract => Some(Value::float(a - b)),
      Operator::Divide
      | Operator::Equal
      | Operator::Quotient
      | Operator::Remainder => None,
    }
  }

  fn hash(&self, value: Value) -> Result<u64> {
    if let Some(text) = self.string_value(value) {
      return Ok(self.hash_text(text));
    }

    let mut hasher = self.hasher.build_hasher();

    let mut budget = Self::HASH_BUDGET;

    self.hash_value(value, &mut budget, &mut hasher)?;

    Ok(hasher.finish())
  }

  fn hash_entry(&self, entry: &[Value], mut budget: usize) -> Result<u64> {
    let mut hasher = self.hasher.build_hasher();

    for value in entry {
      self.hash_value(*value, &mut budget, &mut hasher)?;
    }

    Ok(hasher.finish())
  }

  fn hash_object(
    &self,
    value: Value,
    budget: &mut usize,
    hasher: &mut impl Hasher,
  ) -> Result {
    self.meter.work(1)?;

    match self.heap.get(value.address()) {
      Object::Closure {
        captures,
        prototype,
      } => {
        hasher.write_usize(prototype.index());

        for capture in captures {
          self.hash_value(*capture, budget, hasher)?;
        }
      }
      Object::Instance { fields, structure } => {
        hasher.write_usize(structure.index());

        for field in fields {
          self.hash_value(*field, budget, hasher)?;
        }
      }
      Object::Map(_) | Object::Trie { .. } => {
        let entries = self.map_entries(value)?;

        let count = entries.len() / 2;

        self.meter.work(count)?;

        let share = *budget / count.max(1);

        let total = entries
          .chunks(2)
          .map(|entry| self.hash_entry(entry, share))
          .try_fold(0u64, |total, hash| {
            Ok::<u64, Error>(total.wrapping_add(hash?))
          })?;

        hasher.write_u64(total);

        *budget = budget.saturating_sub(count);
      }
      Object::Pair { .. } => {
        let mut list = value;

        let mut count = 0usize;

        while let Some((first, rest)) = self.split(list)
          && let Some(left) = budget.checked_sub(1)
        {
          *budget = left;

          self.hash_value(first, budget, hasher)?;

          count += 1;

          list = rest;
        }

        hasher.write_usize(count);
      }
      Object::Place { name, .. } => hasher.write_usize(name.index()),
      Object::String(text) => {
        self.meter.work(text.len() / Self::TEXT_STEP)?;

        hasher.write(text.as_bytes());
      }
      Object::Cell(_) => {}
      Object::Entry { .. } | Object::Integer(_) | Object::Node { .. } => {
        unreachable!("internal objects aren't hashed, numbers come first")
      }
    }

    Ok(())
  }

  fn hash_text(&self, text: &str) -> u64 {
    let mut hasher = self.hasher.build_hasher();
    hasher.write(text.as_bytes());
    hasher.finish()
  }

  fn hash_value(
    &self,
    value: Value,
    budget: &mut usize,
    hasher: &mut impl Hasher,
  ) -> Result {
    match self.number(value) {
      None if value.as_object().is_none() => hasher.write_u64(value.bits()),
      None => {
        if let Some(left) = budget.checked_sub(1) {
          *budget = left;

          self.hash_object(value, budget, hasher)?;
        }
      }
      Some(Number::Float(value)) => match Number::truncate(value) {
        Some(integer) if value.fract() == 0.0 => hasher.write_i64(integer),
        _ => hasher.write_u64(value.to_bits()),
      },
      Some(Number::Integer(value)) => hasher.write_i64(value),
    }

    Ok(())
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

  fn insert_child(
    &mut self,
    child: Value,
    shift: u32,
    hash: u64,
    entry: Value,
  ) -> Result<(Value, bool)> {
    let Object::Entry { key, sequence, .. } = self.heap.get(child.address())
    else {
      return self.insert_node(child, shift, hash, entry);
    };

    let (new, value) = self.entry(entry);

    if self.equal(key, new)? {
      let entry = self.heap.allocate(Object::Entry {
        key,
        sequence,
        value,
      });

      return Ok((entry, false));
    }

    let other = self.hash(key)?;

    let empty = self.heap.allocate(Object::Node {
      bitmap: 0,
      children: &[],
    });

    let (node, _) = self.insert_node(empty, shift, other, child)?;

    self.insert_node(node, shift, hash, entry)
  }

  fn insert_node(
    &mut self,
    node: Value,
    shift: u32,
    hash: u64,
    entry: Value,
  ) -> Result<(Value, bool)> {
    let (bitmap, children) = self.node(node);

    let mut children = children.to_vec();

    let (bitmap, index, occupied) = if shift >= u64::BITS {
      let (key, _) = self.entry(entry);

      self.meter.work(children.len())?;

      let index = self.entry_position(&children, key)?;

      (0, index.unwrap_or(children.len()), index.is_some())
    } else {
      let (bit, index) = Self::place(bitmap, shift, hash);

      (bitmap | bit, index, bitmap & bit != 0)
    };

    let added = if occupied {
      let (child, added) = self.insert_child(
        children[index],
        shift + Self::LEVEL_BITS,
        hash,
        entry,
      )?;

      children[index] = child;

      added
    } else {
      children.insert(index, entry);

      true
    };

    let node = self.heap.allocate(Object::Node {
      bitmap,
      children: &children,
    });

    Ok((node, added))
  }

  fn instance(&self, value: Value) -> (StructureId, Vec<Value>) {
    match self.heap.get(value.address()) {
      Object::Instance { fields, structure } => (structure, fields.to_vec()),
      _ => unreachable!("structs with fields are instances"),
    }
  }

  pub(crate) fn integer(&mut self, value: i64) -> Value {
    if let Some(value) = Value::integer(value) {
      return value;
    }

    self.collect(Header::Integer.size());

    self.heap.allocate(Object::Integer(value))
  }

  pub(crate) fn intern(&mut self, name: &str) -> NameId {
    if let Some(index) = self.names.get_index_of(name) {
      return NameId::new(index);
    }

    self.interned += name.len() / size_of::<u64>() + 1;

    NameId::new(self.names.insert_full(name.into()).0)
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

  pub(crate) fn is_instance(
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

  pub(crate) fn map_entries(&self, map: Value) -> Result<Cow<'_, [Value]>> {
    let Some(address) = map.as_object() else {
      return Err(self.kind_error(Kind::Map, map));
    };

    match self.heap.get(address) {
      Object::Map(entries) => Ok(entries.into()),
      Object::Trie { length, root, .. } => {
        let mut entries = Vec::with_capacity(length);

        let mut pending = vec![root];

        while let Some(value) = pending.pop() {
          match self.heap.get(value.address()) {
            Object::Entry {
              key,
              sequence,
              value,
            } => entries.push((sequence, key, value)),
            _ => pending.extend(self.node(value).1),
          }
        }

        entries.sort_unstable_by_key(|(sequence, _, _)| *sequence);

        Ok(
          entries
            .into_iter()
            .flat_map(|(_, key, value)| [key, value])
            .collect::<Vec<Value>>()
            .into(),
        )
      }
      _ => Err(self.kind_error(Kind::Map, map)),
    }
  }

  pub(crate) fn map_find(
    &self,
    map: Value,
    key: Value,
    depth: usize,
  ) -> Result<Option<Value>> {
    self.search(
      map,
      || self.hash(key),
      |other| self.equal_nested(other, key, depth),
    )
  }

  pub(crate) fn map_get(
    &self,
    map: Value,
    key: Value,
  ) -> Result<Option<Value>> {
    self.map_kind(map)?;

    self.map_find(map, key, 0)
  }

  pub(crate) fn map_get_text(
    &self,
    map: Value,
    text: &str,
  ) -> Result<Option<Value>> {
    self.search(
      map,
      || Ok(self.hash_text(text)),
      |other| Ok(self.string_value(other) == Some(text)),
    )
  }

  pub(crate) fn map_kind(&self, map: Value) -> Result {
    if self.kind(map) == Kind::Map {
      Ok(())
    } else {
      Err(self.kind_error(Kind::Map, map))
    }
  }

  pub(crate) fn map_put(
    &mut self,
    map: Value,
    key: Value,
    value: Value,
  ) -> Result<Value> {
    match self.heap.get(map.address()) {
      Object::Trie { length, next, root } => {
        let hash = self.hash(key)?;

        let entry = self.heap.allocate(Object::Entry {
          key,
          sequence: next,
          value,
        });

        let (root, added) = self.insert_node(root, 0, hash, entry)?;

        Ok(self.heap.allocate(Object::Trie {
          length: length + usize::from(added),
          next: next + 1,
          root,
        }))
      }
      Object::Map(entries) => {
        let mut entries = entries.to_vec();

        self.insert(&mut entries, key, value)?;

        self.allocate_map(&entries)
      }
      object => unreachable!("{object:?} is not a map"),
    }
  }

  pub(crate) fn map_remove(&mut self, map: Value, key: Value) -> Result<Value> {
    match self.heap.get(map.address()) {
      Object::Trie { length, next, root } => {
        let hash = self.hash(key)?;

        let Some(root) = self.remove_node(root, 0, hash, key)? else {
          return Ok(map);
        };

        let map = self.heap.allocate(Object::Trie {
          length: length - 1,
          next,
          root,
        });

        if length * 4 > Self::FLAT_WORDS {
          return Ok(map);
        }

        let entries = self.map_entries(map)?.into_owned();

        self.allocate_map(&entries)
      }
      Object::Map(entries) => {
        let mut entries = entries.to_vec();

        let keys = entries.iter().copied().step_by(2);

        match Self::position(keys, |other| self.equal(other, key))? {
          None => Ok(map),
          Some(index) => {
            entries.drain(2 * index..2 * index + 2);

            self.allocate_map(&entries)
          }
        }
      }
      object => unreachable!("{object:?} is not a map"),
    }
  }

  pub(crate) fn matched_items(&self, list: Value) -> Result<Vec<Value>> {
    ensure! {
      self.kind(list) == Kind::List,
      error::NoMatch { value: self.excerpt(list, true) },
    }

    self.items(list)
  }

  fn matches(operator: Operator, ordering: Option<Ordering>) -> bool {
    ordering.is_some_and(|ordering| match operator {
      Operator::Greater => ordering.is_gt(),
      Operator::GreaterOrEqual => ordering.is_ge(),
      Operator::Less => ordering.is_lt(),
      Operator::LessOrEqual => ordering.is_le(),
      Operator::Add
      | Operator::Divide
      | Operator::Equal
      | Operator::Multiply
      | Operator::Quotient
      | Operator::Remainder
      | Operator::Subtract => {
        unreachable!("only ordering operators compare")
      }
    })
  }

  pub(crate) fn merge(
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

  pub(crate) fn name(&self, name: NameId) -> &str {
    &self.names[name.index()]
  }

  pub(crate) fn new(stress: bool, nursery: usize) -> Self {
    static ID: AtomicU64 = AtomicU64::new(0);

    Self {
      constants: Table::default(),
      functions: Table::default(),
      globals: Table::default(),
      hasher: RandomState::new(),
      heap: Heap::new(stress, nursery),
      id: ID.fetch_add(1, atomic::Ordering::Relaxed),
      inputs: Inputs::default(),
      interned: 0,
      memory: usize::MAX,
      meter: Meter::default(),
      names: IndexSet::new(),
      persistent: Vec::new(),
      prototypes: Table::default(),
      roots: Vec::new(),
      structures: Table::default(),
    }
  }

  fn node(&self, node: Value) -> (u32, &[Value]) {
    match self.heap.get(node.address()) {
      Object::Node { bitmap, children } => (bitmap, children),
      object => unreachable!("{object:?} is not a node"),
    }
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

  fn place(bitmap: u32, shift: u32, hash: u64) -> (u32, usize) {
    let bit = 1 << (hash >> shift & ((1 << Self::LEVEL_BITS) - 1));

    let index = (bitmap & (bit - 1)).count_ones();

    (bit, usize::try_from(index).unwrap())
  }

  pub(crate) fn pop(&mut self) -> Value {
    self.roots.pop().unwrap()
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

  fn put_at(&mut self, target: usize, key: Value, value: Value) -> Result {
    self.roots.extend([key, value]);

    self.reserve(Self::MAP_WORDS)?;

    let value = self.pop();
    let key = self.pop();

    self.roots[target] = self.map_put(self.roots[target], key, value)?;

    Ok(())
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

  fn remove_node(
    &mut self,
    node: Value,
    shift: u32,
    hash: u64,
    key: Value,
  ) -> Result<Option<Value>> {
    let (bitmap, children) = self.node(node);

    let mut children = children.to_vec();

    let (bit, index) = if shift >= u64::BITS {
      self.meter.work(children.len())?;

      (0, self.entry_position(&children, key)?)
    } else {
      let (bit, index) = Self::place(bitmap, shift, hash);

      (bit, (bitmap & bit != 0).then_some(index))
    };

    let Some(index) = index else {
      return Ok(None);
    };

    let child = children[index];

    let bitmap = if let Object::Entry { key: other, .. } =
      self.heap.get(child.address())
    {
      if !self.equal(other, key)? {
        return Ok(None);
      }

      children.remove(index);

      bitmap & !bit
    } else {
      let shift = shift + Self::LEVEL_BITS;

      let Some(child) = self.remove_node(child, shift, hash, key)? else {
        return Ok(None);
      };

      children[index] = match self.node(child).1 {
        [only]
          if matches!(self.heap.get(only.address()), Object::Entry { .. }) =>
        {
          *only
        }
        _ => child,
      };

      bitmap
    };

    Ok(Some(self.heap.allocate(Object::Node {
      bitmap,
      children: &children,
    })))
  }

  pub(crate) fn reserve(&mut self, words: usize) -> Result {
    ensure!(words <= self.memory, error::OutOfMemory);

    if !self.heap.is_full(words) {
      return Ok(());
    }

    self.collect(words);

    let other = self.roots.len() + self.interned + words;

    if self.heap.size() + other <= self.memory {
      return Ok(());
    }

    if self.heap.is_bloated() || self.heap.live() + other > self.memory {
      self.sweep(Collection::Major, words);
    }

    if self.heap.live() + other > self.memory {
      self.heap.shrink();

      return Err(error::OutOfMemory.build());
    }

    Ok(())
  }

  pub(crate) fn root(&mut self, value: Value) -> Root {
    let value = Rc::new(Cell::new(value));

    self.persistent.push(Rc::downgrade(&value));

    Root { value, vm: self.id }
  }

  fn search(
    &self,
    map: Value,
    hash: impl FnOnce() -> Result<u64>,
    matches: impl Fn(Value) -> Result<bool>,
  ) -> Result<Option<Value>> {
    let root = match self.heap.get(map.address()) {
      Object::Map(entries) => {
        let keys = entries.iter().copied().step_by(2);

        return Ok(
          Self::position(keys, matches)?.map(|index| entries[2 * index + 1]),
        );
      }
      Object::Trie { root, .. } => root,
      object => unreachable!("{object:?} is not a map"),
    };

    let hash = hash()?;

    let mut node = root;

    let mut shift = 0;

    loop {
      let (bitmap, children) = match self.heap.get(node.address()) {
        Object::Entry { key, value, .. } => {
          return Ok(matches(key)?.then_some(value));
        }
        _ => self.node(node),
      };

      if shift >= u64::BITS {
        let keys = children.iter().map(|entry| self.entry(*entry).0);

        return Ok(
          Self::position(keys, matches)?
            .map(|index| self.entry(children[index]).1),
        );
      }

      let (bit, index) = Self::place(bitmap, shift, hash);

      if bitmap & bit == 0 {
        return Ok(None);
      }

      node = children[index];

      shift += Self::LEVEL_BITS;
    }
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

  fn sweep(&mut self, collection: Collection, words: usize) {
    let cells = self
      .persistent
      .iter()
      .filter_map(Weak::upgrade)
      .collect::<Vec<Rc<Cell<Value>>>>();

    let mut values =
      cells.iter().map(|cell| cell.get()).collect::<Vec<Value>>();

    self.heap.collect(
      collection,
      self
        .roots
        .iter_mut()
        .chain(self.constants.iter_mut())
        .chain(self.globals.iter_mut())
        .chain(self.inputs.iter_mut())
        .chain(&mut values),
      words,
    );

    for (cell, value) in cells.iter().zip(values) {
      cell.set(value);
    }

    self.persistent = cells.iter().map(Rc::downgrade).collect();
  }

  fn text_limit(&self) -> usize {
    self.memory.saturating_mul(size_of::<u64>())
  }

  #[cfg(feature = "jit")]
  pub(crate) fn try_allocate(&mut self, object: Object) -> Option<Value> {
    let size = Header::from(object).size();

    (!self.heap.is_full(size)).then(|| self.heap.allocate(object))
  }

  pub(crate) fn unroot(&self, root: &Root) -> Result<Value> {
    ensure!(root.vm == self.id, error::ForeignRoot);

    Ok(root.value.get())
  }

  pub(crate) fn with(&mut self, entries: &[MapEntry]) -> Result<Value> {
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
