use super::*;

type Arguments = (Vec<Value>, Vec<(NameId, Value)>);

impl Vm {
  const MAX_DEPTH: usize = 64;
  const MAX_FRAMES: usize = 1 << 18;

  fn access(&mut self, object: Value, name: NameId) -> Result<Value> {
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
            .map_get_text(object, name)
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

  pub(crate) fn apply(&mut self, start: usize) -> Result {
    let result = match self.prepare(start, None, None) {
      Ok(Some(frame)) => self.run(frame),
      Ok(None) => Ok(()),
      Err(error) => Err(error),
    };

    if result.is_err() {
      self.roots.truncate(start - 1);
    }

    result
  }

  fn assign(&mut self, to: Target, base: usize, value: Value) {
    match to {
      Target::Local(slot) => self.roots[base + slot.widen().index()] = value,
      Target::Stack => self.roots.push(value),
    }
  }

  fn assign_field(&mut self, name: NameId) -> Result {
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

  fn binary_slow(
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
      return Ok(Value::boolean(self.equal(left, right)));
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

  fn bind(
    &mut self,
    prototype: &Prototype,
    start: usize,
    shape: Option<&CallShape>,
  ) -> Result {
    if prototype.rest {
      let count = self.count(start, shape);

      self.reserve(count * Header::Pair.size());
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
      let rest = self.list(positional.get(expected..).unwrap_or_default());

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
          name: self.name(name),
        })?;

      ensure! {
        slots[slot] == Value::UNDEFINED,
        error::DuplicateLabel { name: self.name(name) },
      }

      slots[slot] = value;
    }

    if let Some(index) = slots[..expected]
      .iter()
      .position(|value| *value == Value::UNDEFINED)
    {
      return Err(match prototype.names.get(index) {
        Some(name) if count == 0 => error::MissingLabel {
          name: self.name(*name),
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
        error::MissingLabel { name: self.name(*name) },
      }
    }

    self.roots.truncate(start);
    self.roots.extend(slots);

    Ok(())
  }

  fn burn(&mut self) -> Result {
    if let Some(fuel) = &mut self.fuel {
      *fuel = fuel.checked_sub(1).context(error::OutOfFuel)?;
    }

    Ok(())
  }

  fn captured(&self, frame: &Frame, capture: CaptureId) -> Value {
    match self.heap.get(self.roots[frame.base - 1].address()) {
      Object::Closure { captures, .. } => captures[capture.index()],
      _ => unreachable!("functions that capture are closures"),
    }
  }

  fn cell(&self, cell: Value) -> Value {
    match self.heap.get(cell.address()) {
      Object::Cell(value) => value,
      _ => unreachable!("boxed variables are stored in cells"),
    }
  }

  fn closure(&mut self, frame: &Frame, id: PrototypeId) -> Value {
    let prototype = self.prototypes[id].clone();

    let count = prototype.captures.len();

    self.reserve(1 + count);

    let captures = prototype
      .captures
      .iter()
      .map(|capture| match capture {
        Capture::Capture(index) => self.captured(frame, *index),
        Capture::Slot(slot) => self.roots[frame.base + slot.index()],
      })
      .collect::<Vec<Value>>();

    self.heap.allocate(Object::Closure {
      captures: &captures,
      prototype: id,
    })
  }

  fn count(&self, start: usize, shape: Option<&CallShape>) -> usize {
    let values = &self.roots[start..];

    let Some(shape) = shape else {
      return values.len();
    };

    values
      .iter()
      .zip(&shape.arguments)
      .map(|(value, argument)| match argument {
        Argument::Spread => self.length(*value).unwrap_or_default(),
        Argument::Label(_) | Argument::Positional => 1,
      })
      .sum()
  }

  fn dispatch(&mut self, frame: &mut Frame, depth: usize) -> Result {
    let mut prototype = self.prototypes[frame.prototype].clone();

    let mut base = frame.base;

    let mut position = frame.position;

    loop {
      let instruction = prototype.code[position];

      position = position.next();

      frame.position = position;

      match instruction {
        Instruction::Access(name) => {
          let object = self.pop();
          let value = self.access(object, name)?;
          self.roots.push(value);
        }
        Instruction::AssignField(name) => self.assign_field(name)?,
        Instruction::AssignGlobal(index) => {
          self.global_value(index)?;
          self.globals[index] = self.pop();
        }
        Instruction::Binary {
          left,
          operator,
          right,
          to,
        } => {
          let right = self.operand(right, base);
          let left = self.operand(left, base);

          let value = match Self::fast(operator, left, right) {
            Some(value) => value,
            None => self.binary_slow(operator, left, right)?,
          };

          self.assign(to, base, value);
        }
        Instruction::Call(count) => {
          let start = self.roots.len() - count;

          if let Some(callee) = self.prepare(start, None, None)? {
            self.frames.push(mem::replace(frame, callee));
            prototype = self.prototypes[frame.prototype].clone();
            base = frame.base;
            position = frame.position;
          }
        }
        Instruction::CallWith(shape) => {
          let shape = &prototype.calls[shape];

          let start = self.roots.len() - shape.arguments.len();

          if let Some(callee) = self.prepare(start, Some(shape), None)? {
            self.frames.push(mem::replace(frame, callee));
            prototype = self.prototypes[frame.prototype].clone();
            base = frame.base;
            position = frame.position;
          }
        }
        Instruction::Capture(index) => {
          let value = self.captured(frame, index);
          self.roots.push(value);
        }
        Instruction::Cell(slot) => {
          self.reserve(Header::Cell.size());

          let slot = base + slot.index();

          self.roots[slot] = self.heap.allocate(Object::Cell(self.roots[slot]));
        }
        Instruction::Closure(prototype) => {
          let closure = self.closure(frame, prototype);
          self.roots.push(closure);
        }
        Instruction::Constant(index) => {
          self.roots.push(self.constants[index]);
        }
        Instruction::Define(index) => self.globals[index] = self.pop(),
        Instruction::Defined(index) => {
          let defined = self.is_defined(index);
          self.roots.push(Value::boolean(defined));
        }
        Instruction::Duplicate => {
          self.roots.push(*self.roots.last().unwrap());
        }
        Instruction::EndHandler => {
          self.handlers.pop();
        }
        Instruction::Field(index) => {
          let instance = self.pop();

          let Object::Instance { fields, .. } =
            self.heap.get(instance.address())
          else {
            unreachable!("fields are only read from tested instances");
          };

          self.roots.push(fields[index.index()]);
        }
        Instruction::Find(target) => {
          let key = self.pop();
          let map = self.pop();

          match self.map_get(map, key)? {
            Some(value) => self.roots.push(value),
            None => position = target,
          }
        }
        Instruction::Global(index) => {
          let value = self.global_value(index)?;
          self.roots.push(value);
        }
        Instruction::Handler(target) => self.handlers.push(Handler {
          frames: self.frames.len(),
          height: self.roots.len(),
          target,
        }),
        Instruction::Instance(structure) => {
          let count = self.structures[structure].fields.len();

          self.reserve(1 + count);

          let start = self.roots.len() - count;

          let instance = self.heap.allocate(Object::Instance {
            fields: &self.roots[start..],
            structure,
          });

          self.roots.truncate(start);
          self.roots.push(instance);
        }
        Instruction::Interpolate(count) => {
          let start = self.roots.len() - count;

          let text = self.roots[start..]
            .iter()
            .map(|value| self.display(*value, false))
            .collect::<String>();

          self.roots.truncate(start);

          let value = self.string(&text);

          self.roots.push(value);
        }
        Instruction::Intrinsic {
          intrinsic,
          left,
          right,
          to,
        } => {
          if intrinsic == Intrinsic::Cons {
            self.reserve(Header::Pair.size());
          }

          let right = if intrinsic.arity() == 2 {
            self.operand(right, base)
          } else {
            Value::NIL
          };

          let left = self.operand(left, base);

          let value = self.intrinsic(intrinsic, left, right)?;

          self.assign(to, base, value);
        }
        Instruction::Invoke(shape) => {
          let shape = &prototype.calls[shape];

          if let Some(callee) = self.invoke(shape, None)? {
            self.frames.push(mem::replace(frame, callee));
            prototype = self.prototypes[frame.prototype].clone();
            base = frame.base;
            position = frame.position;
          }
        }
        Instruction::IsList => {
          let value = self.pop();
          let list = self.kind(value) == Kind::List;
          self.roots.push(Value::boolean(list));
        }
        Instruction::IsMap => {
          let value = self.pop();
          let map = self.kind(value) == Kind::Map;
          self.roots.push(Value::boolean(map));
        }
        Instruction::Iterate(target) => {
          let list = self.pop();

          match self.split(list) {
            Some((first, rest)) => self.roots.extend([rest, first]),
            None if list == Value::EMPTY_LIST => position = target,
            None => return Err(self.kind_error(Kind::List, list)),
          }
        }
        Instruction::Jump(target) => position = target,
        Instruction::JumpIfFalse { operand, target } => {
          if !self.operand(operand, base).is_truthy() {
            position = target;
          }
        }
        Instruction::JumpUnless {
          left,
          operator,
          right,
          target,
        } => {
          let right = self.operand(right, base);
          let left = self.operand(left, base);

          let value = match Self::fast(operator, left, right) {
            Some(value) => value,
            None => self.binary_slow(operator, left, right)?,
          };

          if value == Value::FALSE {
            position = target;
          }
        }
        Instruction::List(count) => {
          self.reserve(count * Header::Pair.size());

          let start = self.roots.len() - count;

          let items = self.roots.split_off(start);

          let list = self.list(&items);

          self.roots.push(list);
        }
        Instruction::ListWith(shape) => {
          let shape = &prototype.calls[shape];

          let start = self.roots.len() - shape.arguments.len();

          ensure! {
            !shape.arguments.iter().zip(&self.roots[start..]).any(
              |(argument, value)| {
                matches!(argument, Argument::Spread)
                  && self.kind(*value) == Kind::Map
              }
            ),
            error::SpreadMap,
          }

          let count = self.count(start, Some(shape));

          self.reserve(count * Header::Pair.size());

          let (items, _) = self.gather(start, Some(shape))?;

          self.roots.truncate(start);

          let list = self.list(&items);

          self.roots.push(list);
        }
        Instruction::Load(slot) => {
          self.roots.push(self.roots[base + slot.index()]);
        }
        Instruction::Loop(target) => {
          self.burn()?;
          position = target;
        }
        Instruction::Map(entries) => {
          let entries = &prototype.entries[entries];

          let start = self.roots.len() - entries.len();

          self.reserve(Self::MAP_WORDS + self.entry_words(entries, start));

          let map = self.heap.allocate(Object::Map(&[]));

          let map = self.merge(map, entries, start)?;

          self.roots.truncate(start);
          self.roots.push(map);
        }
        Instruction::Move { from, to } => {
          let value = self.operand(from, base);
          self.roots[base + to.widen().index()] = value;
        }
        Instruction::NoMatch(slot) => {
          let value = self.roots[base + slot.index()];

          return Err(
            error::NoMatch {
              value: self.display(value, true),
            }
            .build(),
          );
        }
        Instruction::Pop => {
          self.pop();
        }
        Instruction::Raise => {
          let value = self.pop();

          return Err(match self.caught.take() {
            Some((caught, error)) if caught.value.get() == value => error,
            _ => self.raised(value),
          });
        }
        Instruction::Return(operand) => {
          let value = self.operand(operand, base);

          self.roots.truncate(frame.base - 1);
          self.roots.push(value);

          if self.frames.len() == depth {
            return Ok(());
          }

          *frame = self.frames.pop().unwrap();

          prototype = self.prototypes[frame.prototype].clone();
          base = frame.base;
          position = frame.position;
        }
        Instruction::Split {
          first,
          list,
          target,
        } => {
          let list = base + list.index();

          match self.split(self.roots[list]) {
            Some((item, rest)) => {
              self.roots[base + first.index()] = item;
              self.roots[list] = rest;
            }
            None => position = target,
          }
        }
        Instruction::Store(slot) => {
          self.roots[base + slot.index()] = self.pop();
        }
        Instruction::StoreCapture(index) => {
          let value = self.pop();
          let cell = self.captured(frame, index);
          self.heap.set_cell(cell.address(), value);
        }
        Instruction::StoreCell(slot) => {
          let value = self.pop();
          let cell = self.roots[base + slot.index()];
          self.heap.set_cell(cell.address(), value);
        }
        Instruction::Supplied(slot) => {
          let value = self.roots[base + slot.index()];
          self.roots.push(Value::boolean(value != Value::UNDEFINED));
        }
        Instruction::TailCall(count) => {
          let start = self.roots.len() - count;

          if let Some(callee) = self.prepare(start, None, Some(base))? {
            *frame = callee;
            prototype = self.prototypes[frame.prototype].clone();
            base = frame.base;
            position = frame.position;
          }
        }
        Instruction::TailCallWith(shape) => {
          let shape = &prototype.calls[shape];

          let start = self.roots.len() - shape.arguments.len();

          if let Some(callee) = self.prepare(start, Some(shape), Some(base))? {
            *frame = callee;
            prototype = self.prototypes[frame.prototype].clone();
            base = frame.base;
            position = frame.position;
          }
        }
        Instruction::TailInvoke(shape) => {
          let shape = &prototype.calls[shape];

          if let Some(callee) = self.invoke(shape, Some(base))? {
            *frame = callee;
            prototype = self.prototypes[frame.prototype].clone();
            base = frame.base;
            position = frame.position;
          }
        }
        Instruction::Test(structure) => {
          let value = self.pop();
          let matches = self.is_instance(value, structure);
          self.roots.push(Value::boolean(matches));
        }
        Instruction::Unbox(name) => {
          let cell = self.pop();

          let value = self.cell(cell);

          ensure! {
            value != Value::UNDEFINED,
            error::UsedEarly { name: self.name(name) },
          }

          self.roots.push(value);
        }
        Instruction::Undefine(slot) => {
          self.roots[base + slot.index()] = Value::UNDEFINED;
        }
        Instruction::With(entries) => {
          let value = self.with(&prototype.entries[entries])?;
          self.roots.push(value);
        }
        Instruction::Without(entries) => {
          let map = *self.roots.last().unwrap();

          self.map_kind(map)?;

          self.reserve(Self::MAP_WORDS);

          let map = self.pop();

          let map = prototype.entries[entries].iter().fold(
            map,
            |map, entry| match entry {
              MapEntry::Key(key) => self.map_remove(map, self.constants[*key]),
              MapEntry::Spread => map,
            },
          );

          self.roots.push(map);
        }
      }
    }
  }

  fn enter(
    &mut self,
    index: PrototypeId,
    start: usize,
    shape: Option<&CallShape>,
    base: Option<usize>,
  ) -> Result<Option<Frame>> {
    self.burn()?;

    ensure!(self.frames.len() < Self::MAX_FRAMES, error::Recursion);

    let prototype = &self.prototypes[index];

    let locals = prototype.locals;

    let count = self.roots.len() - start;

    if shape.is_some_and(|shape| !shape.is_simple())
      || prototype.rest
      || !prototype.labels.is_empty()
      || count != prototype.positional
    {
      let prototype = prototype.clone();

      self.bind(&prototype, start, shape)?;
    }

    let base = if let Some(base) = base {
      let end = self.roots.len();

      self.roots.copy_within(start - 1..end, base - 1);
      self.roots.truncate(base + end - start);

      base
    } else {
      start
    };

    self.roots.resize(base + locals, Value::NIL);

    Ok(Some(Frame {
      base,
      position: Address::FIRST,
      prototype: index,
    }))
  }

  fn entry_words(&self, entries: &[MapEntry], start: usize) -> usize {
    entries
      .iter()
      .zip(&self.roots[start..])
      .map(|(entry, value)| match entry {
        MapEntry::Key(_) => 2,
        MapEntry::Spread => 2 * self.length(*value).unwrap_or_default(),
      })
      .sum()
  }

  fn error_value(&mut self, error: &Error) -> Value {
    if let Error::Raised { value, .. } = error {
      return value.value.get();
    }

    let message = error.to_string();

    let message_header = Header::String(message.len());

    let instance = Header::Instance {
      fields: 1,
      structure: Self::ERROR,
    };

    self.reserve(message_header.size() + instance.size());

    let message = self.heap.allocate(Object::String(&message));

    self.heap.allocate(Object::Instance {
      fields: &[message],
      structure: Self::ERROR,
    })
  }

  pub(crate) fn execute(&mut self, prototype: PrototypeId) -> Result {
    self.reserve(1);

    let closure = self.heap.allocate(Object::Closure {
      captures: &[],
      prototype,
    });

    self.roots.push(closure);

    self.apply(self.roots.len())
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
          self.insert(values, self.constants[*key], *value);
        }
        MapEntry::Spread => {
          for entry in self.map_entries(*value)?.chunks(2) {
            self.insert(values, entry[0], entry[1]);
          }
        }
      }
    }

    Ok(())
  }

  #[inline]
  fn fast(operator: Operator, left: Value, right: Value) -> Option<Value> {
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

  fn gather(
    &mut self,
    start: usize,
    shape: Option<&CallShape>,
  ) -> Result<Arguments> {
    let values = self.roots[start..].to_vec();

    let Some(shape) = shape else {
      return Ok((values, Vec::new()));
    };

    let mut positional = Vec::new();

    let mut labels = Vec::<(NameId, Value)>::new();

    for (value, argument) in values.into_iter().zip(&shape.arguments) {
      match argument {
        Argument::Label(name) => labels.push((*name, value)),
        Argument::Positional => positional.push(value),
        Argument::Spread => match self.kind(value) {
          Kind::List => positional.extend(self.items(value)?),
          Kind::Map => {
            for entry in self.map_entries(value)?.into_owned().chunks(2) {
              let name = self
                .string_value(entry[0])
                .map(str::to_string)
                .with_context(|| error::UnexpectedKind {
                  actual: self.kind(entry[0]),
                  expected: Kind::String,
                })?;

              labels.push((self.intern(&name), entry[1]));
            }
          }
          kind => return Err(error::Spread { kind }.build()),
        },
      }
    }

    Ok((positional, labels))
  }

  fn global_value(&self, index: GlobalId) -> Result<Value> {
    let value = self.globals[index];

    ensure! {
      value != Value::UNDEFINED,
      error::UsedEarly { name: self.name(self.global_names[index]) },
    }

    Ok(value)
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
            key: self.display(other, false),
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

  fn invoke(
    &mut self,
    shape: &CallShape,
    base: Option<usize>,
  ) -> Result<Option<Frame>> {
    let start = self.roots.len() - shape.arguments.len();

    let name = shape.name.unwrap();

    let receiver = self.roots[start - 1];

    if self.kind(receiver) == Kind::Host {
      self.positional(start, Some(shape))?;
      self.invoke_host(start, name, false)?;
      return Ok(None);
    }

    self.roots[start - 1] = self.access(receiver, name)?;

    self.prepare(start, Some(shape), base)
  }

  fn invoke_host(
    &mut self,
    start: usize,
    name: NameId,
    accessor: bool,
  ) -> Result {
    let name = self.name(name).to_string();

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

    self.roots.truncate(start - 1);
    self.roots.push(value);

    Ok(())
  }

  fn is_instance(&self, value: Value, expected: StructureId) -> bool {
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

  fn locate(&mut self, error: Error, frame: &Frame) -> Error {
    if matches!(
      error,
      Error::OutOfFuel { .. }
        | Error::Raised {
          diagnostic: Some(_),
          ..
        }
        | Error::Syntax { .. }
    ) {
      return error;
    }

    let value = self.error_value(&error);

    let message = match error {
      Error::Raised { message, .. } => message,
      error => error.to_string(),
    };

    let frame = iter::once(frame)
      .chain(self.frames.iter().rev())
      .find(|frame| !self.prototypes[frame.prototype].script.internal)
      .unwrap_or(frame);

    let prototype = &self.prototypes[frame.prototype];

    let diagnostic = Diagnostic::new(
      &prototype.script.name,
      &prototype.script.text,
      prototype.spans[frame.position.previous()],
      &message,
    );

    let value = self.root(value);

    Error::Raised {
      diagnostic: Some(diagnostic.into()),
      message,
      value,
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

  fn merge(
    &mut self,
    map: Value,
    entries: &[MapEntry],
    start: usize,
  ) -> Result<Value> {
    let words = 2 * self.length(map)? + self.entry_words(entries, start);

    if words <= Self::MAP_WORDS {
      let mut values = self.map_entries(map)?.into_owned();

      self.extend(&mut values, entries, start)?;

      return Ok(self.allocate_map(&values));
    }

    let mut map = map;

    for (index, entry) in entries.iter().enumerate() {
      let value = self.roots[start + index];

      map = match entry {
        MapEntry::Key(key) => self.map_put(map, self.constants[*key], value),
        MapEntry::Spread => {
          self.map_kind(value)?;

          if self.length(map)? == 0 {
            value
          } else {
            self
              .map_entries(value)?
              .into_owned()
              .chunks(2)
              .fold(map, |map, entry| self.map_put(map, entry[0], entry[1]))
          }
        }
      };
    }

    Ok(map)
  }

  fn operand(&mut self, operand: Operand, base: usize) -> Value {
    match operand {
      Operand::Constant(index) => self.constants[index.widen()],
      Operand::Local(slot) => self.roots[base + slot.widen().index()],
      Operand::Stack => self.pop(),
    }
  }

  fn pop(&mut self) -> Value {
    self.roots.pop().unwrap()
  }

  fn positional(&mut self, start: usize, shape: Option<&CallShape>) -> Result {
    if shape.is_none_or(CallShape::is_simple) {
      return Ok(());
    }

    let (positional, labels) = self.gather(start, shape)?;

    if let Some((name, _)) = labels.first() {
      return Err(
        error::UnexpectedLabel {
          name: self.name(*name),
        }
        .build(),
      );
    }

    self.roots.truncate(start);
    self.roots.extend(positional);

    Ok(())
  }

  fn prepare(
    &mut self,
    start: usize,
    shape: Option<&CallShape>,
    base: Option<usize>,
  ) -> Result<Option<Frame>> {
    let function = self.roots[start - 1];

    match function.unpack() {
      Unpacked::Accessor(name) => {
        self.positional(start, shape)?;

        let count = self.roots.len() - start;

        ensure! {
          count > 0,
          error::ArgumentsMinimum { actual: count, expected: 1usize },
        }

        self.roots.remove(start - 1);

        let receiver = self.roots[start - 1];

        if self.kind(receiver) == Kind::Host {
          self.invoke_host(start, name, true)?;
          return Ok(None);
        }

        self.roots[start - 1] = self.access(receiver, name)?;

        if count == 1 {
          Ok(None)
        } else {
          self.prepare(start, None, base)
        }
      }
      Unpacked::Function(index) => {
        self.positional(start, shape)?;

        let native = self.functions[index].1.clone();

        let value = self.scope(|scope| {
          let arguments = scope.handles(start);

          let value = native.call(scope, &arguments)?;

          Ok(scope.resolve(value))
        })?;

        self.roots.truncate(start - 1);
        self.roots.push(value);

        Ok(None)
      }
      Unpacked::Object(address)
        if let Object::Closure { prototype, .. } = self.heap.get(address) =>
      {
        self.enter(prototype, start, shape, base)
      }
      Unpacked::Structure(index) => {
        let structure = &self.structures[index];

        ensure! {
          !structure.fields.is_empty(),
          error::NoConstructor { name: &structure.name },
        }

        self.enter(structure.constructor.unwrap(), start, shape, base)
      }
      _ => Err(self.kind_error(Kind::Function, function)),
    }
  }

  pub(crate) fn raised(&mut self, value: Value) -> Error {
    let message = match value.unpack() {
      Unpacked::Object(address)
        if let Object::Instance {
          fields,
          structure: Self::ERROR,
        } = self.heap.get(address) =>
      {
        self.display(fields[0], false)
      }
      _ => format!("uncaught {}", self.display(value, true)),
    };

    Error::Raised {
      diagnostic: None,
      message,
      value: self.root(value),
    }
  }

  fn run(&mut self, mut frame: Frame) -> Result {
    ensure!(self.depth < Self::MAX_DEPTH, error::Recursion);

    self.depth += 1;

    let depth = self.frames.len();

    let handlers = self.handlers.len();

    let result = loop {
      let Err(error) = self.dispatch(&mut frame, depth) else {
        break Ok(());
      };

      let error = self.locate(error, &frame);

      if self.handlers.len() == handlers
        || matches!(error, Error::OutOfFuel { .. })
      {
        self.frames.truncate(depth);
        self.handlers.truncate(handlers);
        break Err(error);
      }

      let Handler {
        frames,
        height,
        target,
      } = self.handlers.pop().unwrap();

      if let Some(handling) = self.frames.drain(frames..).next() {
        frame = handling;
      }

      self.roots.truncate(height);

      let value = self.error_value(&error);

      self.roots.push(value);

      self.caught = Some((self.root(value), error));

      frame.position = target;
    };

    self.depth -= 1;

    result
  }

  fn with(&mut self, entries: &[MapEntry]) -> Result<Value> {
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

    self.reserve(Self::MAP_WORDS + words + self.entry_words(entries, start));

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
            name: self.display(change[0], false),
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

#[cfg(all(test, not(miri)))]
mod tests {
  use {super::*, pretty_assertions::assert_eq};

  #[track_caller]
  fn case(source: &str, expected: &str) {
    let mut vm = Vm::stress();

    let actual = vm.scope(|scope| {
      let value = scope
        .run("foo.fy", source)
        .unwrap_or_else(|error| panic!("{source}: {error}"));

      scope.display(value)
    });

    assert_eq!(actual, expected, "{source}");

    assert!(vm.frames.is_empty());
    assert!(vm.handlers.is_empty());
    assert_eq!(vm.roots, []);
  }

  #[track_caller]
  fn error(source: &str, expected: &str) {
    let mut vm = Vm::stress();

    let actual = vm.scope(|scope| {
      scope.run("foo", source).map(|value| scope.display(value))
    });

    assert_eq!(
      actual.map_err(|error| error.to_string()),
      Err(expected.replace('~', "`")),
      "{source}"
    );

    assert!(vm.frames.is_empty());
    assert!(vm.handlers.is_empty());
    assert_eq!(vm.roots, []);
  }

  #[test]
  fn arithmetic() {
    case("(+ 1 2)", "3");
    case("(+)", "0");
    case("(+ 1 2 3.5)", "6.5");
    case("(- 5)", "-5");
    case("(- 10 1 2)", "7");
    case("(* 2 3 4)", "24");
    case("(/ 6 3)", "2.0");
    case("(/ 2)", "0.5");
    case("(+ 140737488355327 1)", "140737488355328");
    case("[(div 7 2) (mod 7 2) (div -7 2) (mod -7 2)]", "[3 1 -4 1]");
    case(
      "[(floor 1.5) (ceiling 1.5) (round 1.5) (abs -1)]",
      "[1 2 2 1]",
    );
    case("[(max 1 3 2) (min 2 1) (sqrt 4)]", "[3 1 2.0]");
    case(
      "[(< 1 2 3) (< 1 3 2) (>= 2 2) (< \"a\" \"b\")]",
      "[true false true true]",
    );
  }

  #[test]
  fn bindings() {
    case("(let (x 1 y (+ x 1)) [x y])", "[1 2]");
    case("(let (x 1 x (+ x 1)) x)", "2");
    case("(let ([a & b] [1 2 3]) [a b])", "[1 [2 3]]");
    case(
      "(let loop (i 0 sum 0) (if (= i 4) sum (loop (+ i 1) (+ sum i))))",
      "6",
    );
    case(
      "(define [q r] [3 1]) (define {a: b: [c]} {a: q b: [r]}) [a c]",
      "[3 1]",
    );
    case("(define x 1) (set! x 2) (update! x + 5) x", "7");
    case("(define-once x 1) (define y x) y", "1");
    case(
      "(define (f) (define x 1) (define (g) (set! x (+ x 1)) x) (g) (g)) (f)",
      "3",
    );
    case(
      "(define (f n)
         (define (even? n) (if (= n 0) true (odd? (- n 1))))
         (define (odd? n) (if (= n 0) false (even? (- n 1))))
         (even? n))
       (f 11)",
      "false",
    );
    case("(begin (define a 1)) (begin (define b 2) (+ a b))", "3");
    case(
      "(define fs (map [1 2] (fn (x) (fn () x)))) (map fs (fn (f) (f)))",
      "[1 2]",
    );
    case("(define (list + x) (+ x 2)) (list - 1)", "-1");
  }

  #[test]
  fn calls() {
    case("((fn (a & b) [a b]) 1 2 3)", "[1 [2 3]]");
    case("((fn ([a b] c: 4) [a b c]) [1 2] c: 3)", "[1 2 3]");
    case(
      "(define (f a b: c: (+ b 1) d: 9) [a b c d]) (f 1 b: 2 d: 3)",
      "[1 2 3 3]",
    );
    case(
      "(define (f a & r x: 0) [a r x]) (f & [1 2] 3 & {x: 5})",
      "[1 [2 3] 5]",
    );
    case("(define b 2) ((fn (b:) b) b:)", "2");
    case("(map [{a: 1} {a: 2}] .a)", "[1 2]");
    case(
      "(define m {f: (fn (x) (+ x 1))}) [(m.f 1) (.f m 2)]",
      "[2 3]",
    );
    case("(-> [3 1 2] sort (map (fn (x) (* x 2))) first)", "2");
    case("(define (f n) (if (= n 0) n (f (- n 1)))) (f 3000)", "0");
    case(
      "(define (f n) (if (= n 0) 0 (+ 1 (f (- n 1))))) (f 3000)",
      "3000",
    );
  }

  #[test]
  fn collections() {
    case("[1 & [2 3] & [] 4]", "[1 2 3 4]");
    case(
      "{& {a: 1 b: 2} b: 3 \"c d\": 4 5: 6}",
      "{a: 1 b: 3 \"c d\": 4 5: 6}",
    );
    case(
      "(define m {a: 1}) (define n (put m \"b\" 2)) [m n (remove n \"a\")]",
      "[{a: 1} {a: 1 b: 2} {b: 2}]",
    );
    case(
      "[(keys {a: 1}) (values {a: 1}) (entries {a: 1})]",
      "[[\"a\"] [1] [[\"a\" 1]]]",
    );
    case(
      "[(get {a: 1} \"a\") (get {a: 1} \"b\" 2) (get [1 2] 1)]",
      "[1 2 2]",
    );
    case(
      "[(contains? [1 2] 2) (contains? {a: 1} \"b\") (contains? \"foo\" \"oo\")]",
      "[true false true]",
    );
    case(
      "[(length \"fōo\") (length [1 2]) (length {}) (empty? [])]",
      "[3 2 0 true]",
    );
    case(
      "[(range 1 4) (take [1 2 3] 2) (drop [1 2 3] 2) (zip [1 2] [3 4 5])]",
      "[[1 2 3] [1 2] [3] [[1 3] [2 4]]]",
    );
    case(
      "(sort-by [[1 \"b\"] [0 \"a\"] [1 \"a\"]] first)",
      "[[0 \"a\"] [1 \"b\"] [1 \"a\"]]",
    );
    case(
      "[(find [1 2 3] (fn (x) (> x 1))) (any? [1] nil?) (all? [1] number?)]",
      "[2 false true]",
    );
    case("(append [1] [2 3] [4])", "[1 2 3 4]");
  }

  #[test]
  fn control() {
    case(
      "[(and) (and 1 2) (and nil 2) (or) (or nil 2) (or 1 2)]",
      "[true 2 nil false 2 1]",
    );
    case("(cond false => 1 nil => 2 [] => 3 else => 4)", "3");
    case(
      "[(when true 1 2) (when false 1) (unless false 3) (unless true 3)]",
      "[2 nil 3 nil]",
    );
    case("(define n 0) (while (< n 3) (set! n (+ n 1))) n", "3");
    case(
      "(let loop (a 1 b 0) (if (= b 2) a (loop a (let (c (set! a 5)) (+ b 1)))))",
      "1",
    );
    case(
      "(define all []) (for (x [1 2] y [3 4]) (set! all (cons [x y] all))) all",
      "[[2 4] [2 3] [1 4] [1 3]]",
    );
    case(
      "(define fs []) (for (x [1 2]) (set! fs (cons (fn () x) fs))) (map fs (fn (f) (f)))",
      "[2 1]",
    );
  }

  #[test]
  fn equality() {
    case(
      "[(= 1 1.0) (= +nan +nan) (= \"a\" \"a\") (= 'a 'a) (= nil false)]",
      "[true false true true false]",
    );
    case("(= {a: 1 b: [2]} {b: [2] a: 1.0})", "true");
    case(
      "(struct A x) [(= (A 1) (A 1)) (= (A 1) (A 2)) (= A A)]",
      "[true false true]",
    );
  }

  #[test]
  fn errors() {
    error("(foo)", "foo:1:2: ~foo~ is not defined");
    error("(+ 1 \"a\")", "foo:1:1: expected number, found string");
    error("(* 9223372036854775807 2)", "foo:1:1: integer overflow");
    error("(/ 1 0)", "foo:1:1: division by zero");
    error("(1 2)", "foo:1:1: expected function, found integer");
    error("((fn (a) a))", "foo:1:1: expected 1 argument, found 0");
    error(
      "((fn (a & b) a))",
      "foo:1:1: expected at least 1 argument, found 0",
    );
    error("(define (f a:) a) (f)", "foo:1:19: missing ~a:~");
    error(
      "(define (f a:) a) (f a: 1 a: 2)",
      "foo:1:19: ~a:~ is given more than once",
    );
    error("(define (f) 1) (f a: 2)", "foo:1:16: ~f~ takes no ~a:~");
    error(
      "(print a: 1)",
      "foo:1:1: built-in and host functions take no labels, found ~a:~",
    );
    error(
      "(define (f) x) (f) (define x 1)",
      "foo:1:13: ~x~ is used before its definition",
    );
    error(
      "x (define x 1)",
      "foo:1:1: ~x~ is used before its definition",
    );
    error(
      "(define (f) (define g (fn () x)) (g) (define x 1)) (f)",
      "foo:1:30: ~x~ is used before its definition",
    );
    error("(match 1 2 => 3)", "foo:1:1: no pattern matches 1");
    error("(map [1] (fn (x) (error \"bar {x}\")))", "foo:1:18: bar 1");
    error("(drop {} 0)", "foo:1:1: no pattern matches {}");
    error("(map 1 not)", "foo:1:1: no pattern matches 1");
    error("(take {} 0)", "foo:1:1: no pattern matches {}");
    error("(raise [1])", "foo:1:1: uncaught [1]");
    error("{a: 1}.b", "foo:1:7: expected a space before ~.~");
    error("(define m {a: 1}) m.b", "foo:1:19: missing key ~b~");
    error(
      "(struct A x) (define a (A 1)) a.y",
      "foo:1:31: ~A~ has no field or method ~y~",
    );
    error(
      "(struct A x) (with (A 1) y: 1)",
      "foo:1:14: ~A~ has no field or method ~y~",
    );
    error("(define x 1) x.y", "foo:1:14: integer has no field ~y~");
    error(
      "(define m {a: 1}) (set! m.a 2)",
      "foo:1:19: ~a~ can't be assigned because a map never changes, use ~with~ for a changed copy",
    );
    error("(define (f) (+ 1 (f))) (f)", "foo:1:18: too much recursion");
    error("[& {}]", "foo:1:1: maps can't be spread into lists");
    error(
      "(foo) (bar)",
      "foo:1:2: ~foo~ is not defined\nfoo:1:8: ~bar~ is not defined",
    );
  }

  #[test]
  fn exceptions() {
    case("(try 1 (catch _ => 2))", "1");
    case("(try (raise 1) (catch 2 => 3 1 => 4))", "4");
    case(
      "(try (error \"foo\") (catch (Error message) => message))",
      "\"foo\"",
    );
    case(
      "(try (/ 1 0) (catch e => e.message))",
      "\"division by zero\"",
    );
    case(
      "(try (try (raise 1) (catch 2 => 3)) (catch x => [x]))",
      "[1]",
    );
    case("(define x 0) [(try 1 (finally (set! x 2))) x]", "[1 2]");
    case(
      "(define x []) (try (try (raise 1) (finally (set! x (cons 2 x)))) (catch e => (set! x (cons e x)))) x",
      "[1 2]",
    );
    case(
      "(define (f n) (if (= n 0) (raise \"foo\") (+ 1 (f (- n 1))))) [1 (try (f 9) (catch e => e)) 2]",
      "[1 \"foo\" 2]",
    );
    case(
      "(struct NotFound) (try (map [1] (fn (_) (raise NotFound))) (catch NotFound => 1))",
      "1",
    );
    error("(try (error \"foo\") (catch 1 => 2))", "foo:1:6: foo");
    error("(try (error \"foo\") (finally 2))", "foo:1:6: foo");
    error(
      "(try 1 (catch _ => 2) (finally (error \"foo\")))",
      "foo:1:32: foo",
    );
  }

  #[test]
  fn fuel_cannot_be_caught() {
    let mut vm = Vm::stress();

    vm.scope(|scope| scope.run("foo", "").map(|_| ()).unwrap());

    vm.fuel(Some(100));

    vm.scope(|scope| {
      assert_eq!(
        scope
          .run("foo", "(try (while true) (catch _ => 1))")
          .unwrap_err()
          .to_string(),
        "out of fuel"
      );
    });
  }

  #[test]
  fn host_recursion_is_limited() {
    let mut vm = Vm::new();

    vm.raw_function("foo", |scope, _| {
      let bar = scope.global("bar")?;

      scope.call(bar, &[])
    })
    .unwrap();

    vm.scope(|scope| {
      assert_eq!(
        scope
          .run("foo", "(define (bar) (foo))\n(bar)")
          .unwrap_err()
          .to_string(),
        "foo:1:15: too much recursion"
      );
    });
  }

  #[test]
  fn input() {
    let mut vm = Vm::stress();

    vm.input(io::Cursor::new("foo\r\n\nbar"));

    vm.scope(|scope| {
      let lines = scope
        .run("foo", "[(read-line) (read-line) (read-line) (read-line)]")
        .unwrap();

      assert_eq!(scope.display(lines), r#"["foo" "" "bar" nil]"#);
    });
  }

  #[test]
  fn large_maps() {
    for key in ["i", "\"k{i}\"", "[i {a: i}]", "(append (range 0 32) [i])"] {
      let case = |body: &str, expected: &str| {
        case(
          &format!(
            "(define (key i) {key}) (define m (fold (range 0 40) {{}} (fn (m i) (put m (key i) i)))) {body}"
          ),
          expected,
        );
      };

      case("(= (values m) (range 0 40))", "true");
      case("(map [0 39 40] (fn (i) (get m (key i) nil)))", "[0 39 nil]");
      case("(take (values (put m (key 1) 9)) 3)", "[0 9 2]");
      case("(length (put (put m (key 1) 9) (key 40) 9))", "41");
      case("(length (remove (remove m (key 1)) (key 40)))", "39");
      case(
        "(values (fold (range 2 40) m (fn (m i) (remove m (key i)))))",
        "[0 1]",
      );
      case(
        "(= m (fold (range 0 40) m (fn (n i) (put (remove n (key i)) (key i) i))))",
        "true",
      );
      case("(= m (put m (key 1) 9))", "false");
    }

    case(
      "(define m (fold (range 0 40) {} (fn (m i) (put m i i)))) [(get m 1.0) (get m 1.5 nil) (length {& m & m a: 1})]",
      "[1 nil 41]",
    );
  }

  #[test]
  fn modules() {
    let mut vm = Vm::stress();

    vm.loader(|module| match module {
      "lib/foo" => Ok(
        "(struct Foo x) (define y 1) (define (f) (set! y (+ y 1)) y) (define z 2) (export Foo f y)".into(),
      ),
      "cycle" => Ok("(import cycle)".into()),
      "bad" => Ok("(+ 1 nil)".into()),
      module => Err(error::UndefinedModule { module }.build()),
    });

    let mut case = |source: &str, expected: &str| {
      vm.scope(|scope| {
        let actual = match scope.run("foo", source) {
          Err(error) => error.to_string(),
          Ok(value) => scope.display(value),
        };

        assert_eq!(actual, expected.replace('~', "`"));
      });
    };

    case(
      "(import lib/foo) (match (foo.Foo 3) (foo.Foo x) => [x (foo.f) foo.y])",
      "[3 2 2]",
    );
    case("(import lib/foo as: g only: [f]) (f)", "3");
    case("(import lib/foo as: g) (g.f)", "4");
    case(
      "(import lib/foo) foo.z",
      "foo:1:18: ~lib/foo~ does not export ~z~",
    );
    case(
      "(import lib/foo) foo",
      "foo:1:18: ~foo~ is a module and can't be used as a value",
    );
    case(
      "(import lib/foo only: [f]) (set! f 1)",
      "foo:1:34: ~f~ can't be assigned",
    );
    case("(import cycle)", "~cycle~ imports itself");
    case("(import bad)", "bad.fy:1:1: expected number, found nil");
    case("(import baz)", "module ~baz~ was not found");
  }

  #[test]
  fn patterns() {
    #[track_caller]
    fn matches(value: &str, pattern: &str, expected: &str) {
      case(
        &format!(
          "(struct Foo a b: 2) (struct Bar) (match {value} {pattern} _ => 0)"
        ),
        expected,
      );
    }

    matches("1", "1 => 2", "2");
    matches("\"a\"", "\"a\" => 2", "2");
    matches("[1 2]", "[a] => a [a b] => b", "2");
    matches("[1 2]", "[a & b] => b", "[2]");
    matches("1", "[& a] => a", "0");
    matches("{a: 1 b: 2}", "{c:} => c {a: & r} => [a r]", "[1 {b: 2}]");
    matches("(Foo 1)", "(Foo x) => x", "1");
    matches("(Foo 1 b: 3)", "(Foo b: 2) => 1 (Foo b:) => b", "3");
    matches("(Foo b: 3 a: 4)", "(Foo x b: y) => [x y]", "[4 3]");
    matches("Bar", "(Foo _) => 1 Bar => 2", "2");
    matches("3", "(or 1 2) => 1 (when x (> x 2)) => x", "3");
    matches("[2 1]", "(or [1 x] [x 1]) => x", "2");
    matches("'(a 1)", "['b x] => 1 ['a x] => x", "1");
    matches(
      "[Foo? (Foo? (Foo 1)) (Foo? 1)]",
      "[_ a b] => [a b]",
      "[true false]",
    );
  }

  #[test]
  fn quotes() {
    case(
      "'(a \"b\" 1 [c] x: 2 p.q)",
      "[a \"b\" 1 [c] [: x 2] [. p q]]",
    );
    case(
      "(define x [2 3]) ~(1 ,(+ 1 1) ,@x a)"
        .replace('~', "`")
        .as_str(),
      "[1 2 2 3 a]",
    );
    case(
      "[(quote a) .b print (fn () 1) sort]",
      "[a .b <print> <fn> <sort>]",
    );
  }

  #[test]
  fn redefinitions() {
    let mut vm = Vm::stress();

    vm.scope(|scope| {
      scope.run("foo", "(define (f) 1) (define (g) (f))").unwrap();
      scope
        .run("foo", "(define (f) 2) (define-once f 3)")
        .unwrap_err();
      scope.run("foo", "(define (f) 2)").unwrap();
      scope.run("foo", "(define-once f 3)").unwrap();

      let g = scope.global("g").unwrap();

      let value = scope.call(g, &[]).unwrap();

      assert_eq!(scope.display(value), "2");
    });
  }

  #[test]
  fn strings() {
    case("(let (x 1 y \"b\") \"a{x}{y}{[y]}\")", "\"a1b[\\\"b\\\"]\"");
    case("\"\\{\\n\"", "\"\\{\\n\"");
    case(
      "[(split \"a,b\" \",\") (join [1 \"a\"] \"-\") (trim \" a \") (words \" a b \")]",
      "[[\"a\" \"b\"] \"1-a\" \"a\" [\"a\" \"b\"]]",
    );
    case(
      "[(slice \"fōo\" 1 2) (characters \"ab\") (string 1 \"a\") (symbol \"a\")]",
      "[\"ō\" [\"a\" \"b\"] \"1a\" a]",
    );
    case(
      "[(replace \"aa\" \"a\" \"b\") (starts-with? \"ab\" \"a\") (ends-with? \"ab\" \"a\")]",
      "[\"bb\" true false]",
    );
    case(
      "[(uppercase \"a\") (lowercase \"A\") (parse-number \"-1\") (parse-number \"1.5\")]",
      "[\"A\" \"a\" -1 1.5]",
    );
    error("(parse-number \"a\")", "foo:1:1: ~a~ is not a number");
    error(
      "(slice \"ab\" 1 3)",
      "foo:1:1: slice from 1 to 3 is out of range for length 2",
    );
  }

  #[test]
  fn structs() {
    case(
      "(struct Foo a b c: (+ 1 2)) [(Foo 1 2) (Foo b: 1 a: 2 c: 4)]",
      "[(Foo 1 2 c: 3) (Foo 2 1 c: 4)]",
    );
    case(
      "(struct Foo a) (define x (Foo 1)) [(with x a: 2) x.a (map [3] Foo)]",
      "[(Foo 2) 1 [(Foo 3)]]",
    );
    case("(struct Foo) [Foo (Foo? Foo)]", "[Foo true]");
    error(
      "(struct Foo) (Foo)",
      "foo:1:14: ~Foo~ has no fields, write it without parentheses",
    );
    error("(struct Foo a) (Foo)", "foo:1:16: missing ~a:~");
  }
}
