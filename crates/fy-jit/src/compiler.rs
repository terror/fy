use super::*;

pub(crate) struct Compiler<'a> {
  address: Address,
  base: Value,
  blocks: BTreeMap<Address, Block>,
  builder: FunctionBuilder<'a>,
  constants: &'a [u64],
  context: Value,
  departures: Vec<Departure>,
  exit: Block,
  floats: HashMap<Value, Value>,
  height: usize,
  heights: &'a BTreeMap<Address, usize>,
  id: PrototypeId,
  immediates: HashSet<Value>,
  integers: HashSet<Value>,
  layout: Layout,
  leaf: *const u8,
  leaf_signature: SigRef,
  prototype: &'a Prototype,
  prototypes: &'a Table<PrototypeId, Rc<Prototype>>,
  resume: Value,
  resumes: BTreeSet<Address>,
  saved: HashMap<usize, Value>,
  signature: SigRef,
  size: usize,
  storage: Storage,
  stubs: BTreeMap<Address, Block>,
  targets: BTreeSet<Address>,
  variables: Vec<Variable>,
}

impl<'a> Compiler<'a> {
  const CALLEE: i32 = -8;
  const MAX_FIELDS: usize = 8;
  const MAX_ITEMS: usize = 4;
  const PAIR_SIZE: usize = 3;

  pub(super) fn address_of(&mut self, value: Value) -> Value {
    let shifted = self.builder.ins().ishl_imm_u(value, 16);
    let bytes = self.builder.ins().ushr_imm_u(shifted, 13);
    let heap = self.field(offset_of!(Context, heap));

    self.builder.ins().iadd(heap, bytes)
  }

  fn allocate(
    &mut self,
    size: usize,
    slow: Block,
    words: impl FnOnce(&mut Self, Value) -> (Vec<Value>, Value),
    otherwise: impl FnOnce(&mut Self) -> Value,
  ) -> Value {
    let done = self.block();
    let fits = self.block();

    let result = self.builder.append_block_param(done, I64);

    self.builder.set_cold_block(slow);

    let next = self.field(offset_of!(Context, heap_next));
    let limit = self.field(offset_of!(Context, heap_limit));

    let end = self
      .builder
      .ins()
      .iadd_imm_s(next, i64::try_from(size).unwrap());

    let condition =
      self
        .builder
        .ins()
        .icmp(IntCC::UnsignedLessThanOrEqual, end, limit);

    self.branch(condition, fits, slow);
    self.continue_in(fits);

    let (words, value) = words(self, next);

    let heap = self.field(offset_of!(Context, heap));
    let bytes = self.builder.ins().ishl_imm_u(next, 3);
    let start = self.builder.ins().iadd(heap, bytes);

    for (index, word) in words.into_iter().enumerate() {
      self.store(word, start, index);
    }

    self.set_field(offset_of!(Context, heap_next), end);
    self.builder.ins().jump(done, &[value.into()]);

    let saved = self.saved.clone();

    self.continue_in(slow);

    let value = otherwise(self);

    self.builder.ins().jump(done, &[value.into()]);

    self
      .saved
      .retain(|index, value| saved.get(index) == Some(value));

    self.continue_in(done);

    result
  }

  fn are_floats(&mut self, left: Value, right: Value) -> Value {
    let left = self.is_float(left);
    let right = self.is_float(right);

    self.builder.ins().band(left, right)
  }

  fn are_integers(&mut self, left: Value, right: Value) -> Value {
    match (
      self.integers.contains(&left),
      self.integers.contains(&right),
    ) {
      (false, true) => self.is_tagged(left, self.layout.integer),
      (true, false) => self.is_tagged(right, self.layout.integer),
      _ => {
        let left = self.is_tagged(left, self.layout.integer);
        let right = self.is_tagged(right, self.layout.integer);

        self.builder.ins().band(left, right)
      }
    }
  }

  fn arithmetic(
    &mut self,
    operator: Operator,
    left: Value,
    right: Value,
  ) -> Value {
    if operator == Operator::Divide
      || Self::has_floats(operator)
        && (self.floats.contains_key(&left) || self.floats.contains_key(&right))
    {
      let left = self.widen(left);
      let right = self.widen(right);

      let (boxed, value) = self.float(operator, left, right);

      self.floats.insert(boxed, value);

      return boxed;
    }

    let done = self.block();

    let result = self.builder.append_block_param(done, I64);

    let integers = self.block();
    let other = self.block();
    let slow = self.block();

    self.builder.set_cold_block(slow);

    let condition = self.are_integers(left, right);

    self.branch(condition, integers, other);

    self.continue_in(integers);

    let value = self.integer(operator, left, right, slow);

    self.builder.ins().jump(done, &[value.into()]);

    self.continue_in(other);

    if Self::has_floats(operator) {
      let floats = self.block();

      let condition = self.are_floats(left, right);

      self.branch(condition, floats, slow);
      self.continue_in(floats);

      let [left, right] = [left, right].map(|value| self.unboxed(value));

      let (boxed, _) = self.float(operator, left, right);

      self.builder.ins().jump(done, &[boxed.into()]);
    } else {
      self.builder.ins().jump(slow, &[]);
    }

    self.continue_in(slow);

    let value = self.call_leaf(&[left, right], false);

    self.builder.ins().jump(done, &[value.into()]);

    self.continue_in(done);

    result
  }

  fn assign(&mut self, to: Target, value: Value) {
    match to {
      Target::Local(slot) => self.write(slot.widen(), value),
      Target::Stack => self.push(value),
    }
  }

  fn binary(&mut self, operator: Operator, left: Value, right: Value) -> Value {
    if let Some(comparison) = Comparison::new(operator) {
      let condition = self.compare(comparison, left, right);
      self.boolean(condition)
    } else {
      self.arithmetic(operator, left, right)
    }
  }

  fn block(&mut self) -> Block {
    self.builder.create_block()
  }

  fn body(&mut self) {
    let mut open = false;

    for (address, instruction) in self.prototype.code.entries() {
      let Some(height) = self.heights.get(&address) else {
        continue;
      };

      if let Some(block) = self.blocks.get(&address).copied() {
        if open {
          self.builder.ins().jump(block, &[]);
        }

        self.forget();
        self.builder.switch_to_block(block);

        open = true;
      }

      if let Some(stub) = self.stubs.get(&address).copied()
        && !self.blocks.contains_key(&address)
      {
        assert!(!open);

        self.forget();
        self.builder.switch_to_block(stub);
        self.restore(address);

        open = true;
      }

      if !open {
        continue;
      }

      self.address = address;
      self.height = *height;

      let flow = Flow::from(*instruction);

      if flow.is_interpreted() {
        self.step();
      } else {
        self.instruction(*instruction);
      }

      open = flow == Flow::Continue;
    }
  }

  fn boolean(&mut self, condition: Value) -> Value {
    let no = self.immediate(self.layout.no);
    let yes = self.immediate(self.layout.yes);

    self.builder.ins().select(condition, yes, no)
  }

  fn branch(&mut self, condition: Value, then: Block, otherwise: Block) {
    self
      .builder
      .ins()
      .brif(condition, then, &[], otherwise, &[]);
  }

  fn call(&mut self, count: usize) {
    let entry = self.callee(count);

    let first = self.prototype.locals + self.height - count;

    let base = self
      .builder
      .ins()
      .iadd_imm_s(self.base, i64::from(Self::word_offset(first)));

    let code = self.check(entry, base);

    let length = self.field(offset_of!(Context, frames_length));
    let limit = self.field(offset_of!(Context, frames_limit));

    let fits = self
      .builder
      .ins()
      .icmp(IntCC::UnsignedLessThan, length, limit);

    self.guard(fits);
    self.flush();

    let frame = self.frame(length);

    let index = self.index(self.base);
    let position = self.half(self.address.next().index());
    let prototype = self.half(self.id.index());

    for (offset, value) in [
      (offset_of!(Frame, base), index),
      (offset_of!(Frame, position), position),
      (offset_of!(Frame, prototype), prototype),
    ] {
      self.store_at(value, frame, Self::offset(offset));
    }

    let length = self.builder.ins().iadd_imm_s(length, 1);

    self.set_field(offset_of!(Context, frames_length), length);

    let start = self.word(0);

    self.transfer(code, base, start);
  }

  fn call_leaf(&mut self, operands: &[Value], windowed: bool) -> Value {
    let [left, right, last] =
      [0, 1, 2].map(|index| operands.get(index).copied().unwrap_or(self.base));

    let place = self.immediate(
      (self.id.index() as u64) << u32::BITS | self.address.index() as u64,
    );

    let length = self.word(if windowed {
      self.prototype.locals + self.height
    } else {
      0
    });

    let leaf = self.word(self.leaf as usize);

    let call = self.builder.ins().call_indirect(
      self.leaf_signature,
      leaf,
      &[self.context, self.base, place, length, left, right, last],
    );

    let value = self.builder.inst_results(call)[0];

    let succeeded = self.is_not(value, Jit::FAILED);

    self.guard(succeeded);

    value
  }

  fn callee(&mut self, count: usize) -> Value {
    let index = self.prototype.locals + self.height - count - 1;

    let function = self.get(index);

    let object = self.is_tagged(function, self.layout.object);

    self.guard(object);

    let address = self.address_of(function);

    let closure = self.is_kind(address, self.layout.closure);

    self.guard(closure);

    let header = self.load(address, 0);

    let prototype = self.builder.ins().ushr_imm_u(header, 32);

    let entries = self.field(offset_of!(Context, entries));
    let length = self.field(offset_of!(Context, entries_length));

    let known =
      self
        .builder
        .ins()
        .icmp(IntCC::UnsignedLessThan, prototype, length);

    self.guard(known);

    let entry = self.entry(entries, prototype);

    let parameters =
      self.load_at(entry, Self::offset(offset_of!(Entry, parameters)));

    let count = self.word(count);

    let matches = self.builder.ins().icmp(IntCC::Equal, parameters, count);

    self.guard(matches);

    entry
  }

  fn capture(&mut self, capture: CaptureId) -> Value {
    let closure = self.load_at(self.base, Self::CALLEE);

    let address = self.address_of(closure);

    self.load(address, 1 + capture.index())
  }

  fn check(&mut self, entry: Value, base: Value) -> Value {
    let index = self.index(base);
    let limit = self.field(offset_of!(Context, roots_limit));
    let size = self.load_at(entry, Self::offset(offset_of!(Entry, size)));

    let end = self.builder.ins().iadd(index, size);

    let fits = self.builder.ins().icmp(IntCC::UnsignedLessThan, end, limit);

    self.guard(fits);

    self.load_at(entry, Self::offset(offset_of!(Entry, code)))
  }

  fn closure(&mut self, id: PrototypeId) -> Value {
    let captures = &self.prototypes[id].captures;

    if captures.len() > Self::MAX_FIELDS {
      return self.windowed();
    }

    let captures = captures
      .iter()
      .map(|capture| match capture {
        Capture::Capture(capture) => self.capture(*capture),
        Capture::Slot(slot) => self.read(*slot),
      })
      .collect::<Vec<Value>>();

    let header = Self::header(self.layout.closure, id.index(), captures.len());

    self.object(header, &captures, Self::windowed)
  }

  fn compare(
    &mut self,
    comparison: Comparison,
    left: Value,
    right: Value,
  ) -> Value {
    if comparison == Comparison::Equal
      && (self.immediates.contains(&left) || self.immediates.contains(&right))
    {
      return self.builder.ins().icmp(IntCC::Equal, left, right);
    }

    let done = self.block();

    let result = self.builder.append_block_param(done, I8);

    let integers = self.block();
    let other = self.block();
    let slow = self.block();

    let condition = self.are_integers(left, right);

    self.branch(condition, integers, other);

    self.continue_in(integers);

    let shifted =
      [left, right].map(|value| self.builder.ins().ishl_imm_u(value, 16));

    let condition =
      self
        .builder
        .ins()
        .icmp(comparison.integer(), shifted[0], shifted[1]);

    self.builder.ins().jump(done, &[condition.into()]);

    self.continue_in(other);

    if let Some(float) = comparison.float() {
      let floats = self.block();

      let condition = self.are_floats(left, right);

      self.branch(condition, floats, slow);
      self.continue_in(floats);

      let [left, right] = [left, right].map(|value| self.unboxed(value));

      let condition = self.builder.ins().fcmp(float, left, right);

      self.builder.ins().jump(done, &[condition.into()]);
    } else {
      self.builder.ins().jump(slow, &[]);
    }

    self.continue_in(slow);

    let value = self.call_leaf(&[left, right], false);

    let condition = self.is(value, self.layout.yes);

    self.builder.ins().jump(done, &[condition.into()]);

    self.continue_in(done);

    result
  }

  pub(crate) fn compile(
    mut self,
    target: TargetFrontendConfig,
  ) -> (BTreeSet<Address>, usize) {
    self.scan();

    self.enter();
    self.body();
    self.exits();
    self.builder.seal_all_blocks();
    self.builder.finalize(target);

    (self.resumes, self.size)
  }

  fn cons(&mut self, operands: &[Value]) -> Value {
    let [first, rest] = [operands[0], operands[1]];

    let list = self.block();
    let other = self.block();
    let slow = self.block();

    let empty = self.is(rest, self.layout.empty);

    self.branch(empty, list, other);
    self.continue_in(other);

    let (pair, _, other) = self.split(rest);

    self.continue_in(other);
    self.builder.ins().jump(slow, &[]);
    self.continue_in(pair);
    self.builder.ins().jump(list, &[]);
    self.continue_in(list);

    self.pairs(&[first], rest, slow, |this| this.call_leaf(operands, false))
  }

  fn constant(&mut self, constant: ConstantId) -> Value {
    let bits = self.constants[constant.index()];

    if self.layout.is_object(bits) {
      let constants = self.field(offset_of!(Context, constants));

      return self.load(constants, constant.index());
    }

    let value = self.immediate(bits);

    if self.layout.is_integer(bits) {
      self.integers.insert(value);
    } else if self.layout.is_float(bits) {
      let float = self.unboxed(value);
      self.floats.insert(value, float);
    } else {
      self.immediates.insert(value);
    }

    value
  }

  fn consumed(&self) -> usize {
    self.height + 1 - self.heights[&self.address.next()]
  }

  fn continue_in(&mut self, block: Block) {
    self.builder.seal_block(block);
    self.builder.switch_to_block(block);
  }

  fn enter(&mut self) {
    for address in &self.targets {
      self.blocks.insert(*address, self.builder.create_block());
    }

    let mut switch = Switch::new();

    for address in &self.resumes {
      let block = self.builder.create_block();
      switch.set_entry(address.index() as u128, block);
      self.stubs.insert(*address, block);
    }

    let other = self.block();

    self.builder.set_cold_block(other);

    switch.emit(&mut self.builder, self.resume, other);

    self.continue_in(other);

    let id = self.word(self.id.index());

    self.leave(self.base, self.resume, id);

    for (address, stub) in self.stubs.clone() {
      self.builder.seal_block(stub);

      if let Some(block) = self.blocks.get(&address).copied() {
        self.builder.switch_to_block(stub);
        self.restore(address);
        self.builder.ins().jump(block, &[]);
      }
    }
  }

  fn entry(&mut self, entries: Value, prototype: Value) -> Value {
    let bytes = self
      .builder
      .ins()
      .imul_imm_s(prototype, i64::try_from(size_of::<Entry>()).unwrap());

    self.builder.ins().iadd(entries, bytes)
  }

  fn exit(&mut self) {
    self.builder.switch_to_block(self.exit);

    let parameters = self.builder.block_params(self.exit).to_vec();

    let index = self.index(self.base);

    let length = self.builder.ins().iadd(index, parameters[1]);

    self.set_field(offset_of!(Context, roots_length), length);

    let id = self.word(self.id.index());

    self.leave(self.base, parameters[0], id);
  }

  fn exits(&mut self) {
    for Departure {
      address,
      block,
      height,
      saved,
    } in mem::take(&mut self.departures)
    {
      self.address = address;
      self.height = height;
      self.saved = saved;

      self.continue_in(block);
      self.step();
    }

    self.exit();
  }

  fn field(&mut self, offset: usize) -> Value {
    self.load_at(self.context, Self::offset(offset))
  }

  fn float(
    &mut self,
    operator: Operator,
    left: Value,
    right: Value,
  ) -> (Value, Value) {
    let value = match operator {
      Operator::Add => self.builder.ins().fadd(left, right),
      Operator::Divide => {
        let zero = self.builder.ins().f64const(0.0);

        let divides = self.builder.ins().fcmp(FloatCC::NotEqual, right, zero);

        self.guard(divides);

        self.builder.ins().fdiv(left, right)
      }
      Operator::Multiply => self.builder.ins().fmul(left, right),
      Operator::Subtract => self.builder.ins().fsub(left, right),
      _ => unreachable!("{operator:?} has no floats"),
    };

    let bits = self.builder.ins().bitcast(I64, MemFlagsData::new(), value);

    let ordered = self.builder.ins().fcmp(FloatCC::Ordered, value, value);

    let nan = self.immediate(self.layout.nan);

    (self.builder.ins().select(ordered, bits, nan), value)
  }

  fn flush(&mut self) {
    if self.storage == Storage::Memory {
      return;
    }

    for index in 0..self.prototype.locals + self.height {
      let value = self.get(index);
      self.save(index, value);
    }
  }

  fn forget(&mut self) {
    self.floats.clear();
    self.immediates.clear();
    self.integers.clear();
    self.saved.clear();
  }

  fn frame(&mut self, index: Value) -> Value {
    let frames = self.field(offset_of!(Context, frames));

    let bytes = self
      .builder
      .ins()
      .imul_imm_s(index, i64::try_from(size_of::<Frame>()).unwrap());

    self.builder.ins().iadd(frames, bytes)
  }

  fn get(&mut self, index: usize) -> Value {
    match self.storage {
      Storage::Memory => {
        if let Some(value) = self.saved.get(&index) {
          return *value;
        }

        let value = self.load(self.base, index);

        self.saved.insert(index, value);

        value
      }
      Storage::Registers => self.builder.use_var(self.variables[index]),
    }
  }

  fn global(&mut self, index: usize) -> Value {
    let globals = self.field(offset_of!(Context, globals));

    self.load(globals, index)
  }

  fn guard(&mut self, condition: Value) {
    let exit = match self.departures.last() {
      Some(departure) if departure.address == self.address => departure.block,
      _ => {
        let block = self.block();

        self.builder.set_cold_block(block);

        self.departures.push(Departure {
          address: self.address,
          block,
          height: self.heights[&self.address],
          saved: match self.storage {
            Storage::Memory => HashMap::new(),
            Storage::Registers => self.saved.clone(),
          },
        });

        block
      }
    };

    let next = self.block();

    self.branch(condition, next, exit);
    self.continue_in(next);
  }

  fn guard_defined(&mut self, value: Value) {
    let defined = self.is_not(value, self.layout.undefined);

    self.guard(defined);
  }

  fn half(&mut self, value: usize) -> Value {
    self
      .builder
      .ins()
      .iconst(I32, i64::try_from(value).unwrap())
  }

  fn has_floats(operator: Operator) -> bool {
    matches!(
      operator,
      Operator::Add | Operator::Multiply | Operator::Subtract
    )
  }

  fn header(kind: u64, index: usize, count: usize) -> u64 {
    (index as u64) << 32 | (count as u64) << 8 | kind
  }

  fn immediate(&mut self, bits: u64) -> Value {
    self.builder.ins().iconst(I64, bits.cast_signed())
  }

  fn index(&mut self, pointer: Value) -> Value {
    let roots = self.field(offset_of!(Context, roots));

    let bytes = self.builder.ins().isub(pointer, roots);

    self.builder.ins().ushr_imm_u(bytes, 3)
  }

  fn instance(&mut self, structure: StructureId, count: usize) -> Value {
    if count > Self::MAX_FIELDS {
      return self.windowed();
    }

    let fields = self.top(count);

    let header = Self::header(self.layout.instance, structure.index(), count);

    self.object(header, &fields, Self::windowed)
  }

  fn instruction(&mut self, instruction: Instruction) {
    match instruction {
      Instruction::Access(_)
      | Instruction::IsList
      | Instruction::IsMap
      | Instruction::IsRecord
      | Instruction::Test(_) => {
        let value = self.pop();
        let result = self.call_leaf(&[value], false);
        self.push(result);
      }
      Instruction::AssignGlobal(index) => {
        let old = self.global(index.index());
        self.guard_defined(old);
        let value = self.pop();
        self.set_global(index.index(), value);
      }
      Instruction::Binary {
        left,
        operator,
        right,
        to,
      } => {
        let right = self.operand(right);
        let left = self.operand(left);
        let value = self.binary(operator, left, right);
        self.assign(to, value);
      }
      Instruction::Call(count) => {
        self.call(count);
      }
      Instruction::Capture(capture) => {
        let value = self.capture(capture);
        self.push(value);
      }
      Instruction::Cell(slot) => {
        let value = self.read(slot);
        let cell = self.object(self.layout.cell, &[value], |this| {
          this.call_leaf(&[value], false)
        });
        self.write(slot, cell);
      }
      Instruction::Closure(prototype) => {
        let closure = self.closure(prototype);
        self.push(closure);
      }
      Instruction::Constant(constant) => {
        let value = self.constant(constant);
        self.push(value);
      }
      Instruction::Define(index) => {
        let value = self.pop();
        self.set_global(index.index(), value);
      }
      Instruction::Defined(index) => {
        let value = self.global(index.index());
        let defined = self.is_not(value, self.layout.undefined);
        let value = self.boolean(defined);
        self.push(value);
      }
      Instruction::Duplicate => {
        let value = self.pop();
        self.push(value);
        self.push(value);
      }
      Instruction::Field(field) => {
        let value = self.pop();
        let address = self.address_of(value);
        let field = self.load(address, 1 + field.index());
        self.push(field);
      }
      Instruction::Global(index) => {
        let value = self.global(index.index());
        self.guard_defined(value);
        self.push(value);
      }
      Instruction::Instance(structure) => {
        let count = self.consumed();
        let value = self.instance(structure, count);

        self.height -= count;

        self.push(value);
      }
      Instruction::List(count) => {
        let value = self.list(count);

        self.height -= count;

        self.push(value);
      }
      Instruction::Intrinsic {
        intrinsic,
        left,
        right,
        to,
      } => {
        let last = (intrinsic.arity() == 3).then(|| self.pop());
        let right = (intrinsic.arity() > 1).then(|| self.operand(right));
        let left = self.operand(left);

        let operands = iter::once(left)
          .chain(right)
          .chain(last)
          .collect::<Vec<Value>>();

        let value = self.intrinsic(intrinsic, &operands);

        self.assign(to, value);
      }
      Instruction::Iterate(target) => {
        let list = self.pop();

        let (pair, address, other) = self.split(list);

        self.continue_in(other);

        let empty = self.is(list, self.layout.empty);

        self.guard(empty);

        self.builder.ins().jump(self.blocks[&target], &[]);

        self.continue_in(pair);

        let first = self.load(address, 1);
        let rest = self.load(address, 2);

        self.push(rest);
        self.push(first);
      }
      Instruction::Jump(target) | Instruction::Loop(target) => {
        self.builder.ins().jump(self.blocks[&target], &[]);
      }
      Instruction::JumpUnless {
        expected,
        operand,
        target,
      } => {
        let value = self.operand(operand);
        let truthy = self.is_truthy(value);
        self.unless(truthy, expected, target);
      }
      Instruction::JumpUnlessBinary {
        expected,
        left,
        operator,
        right,
        target,
      } => {
        let right = self.operand(right);
        let left = self.operand(left);

        let condition = if let Some(comparison) = Comparison::new(operator) {
          self.compare(comparison, left, right)
        } else {
          let value = self.arithmetic(operator, left, right);
          self.is_truthy(value)
        };

        self.unless(condition, expected, target);
      }
      Instruction::Load(slot) => {
        let value = self.read(slot);
        self.push(value);
      }
      Instruction::Move { from, to } => {
        let value = self.operand(from);
        self.write(to.widen(), value);
      }
      Instruction::Pop => {
        self.pop();
      }
      Instruction::Return(operand) => {
        let value = self.operand(operand);
        self.return_value(value);
      }
      Instruction::Split {
        first,
        list,
        target,
      } => {
        let value = self.read(list);

        let (pair, address, other) = self.split(value);

        self.continue_in(other);

        self.builder.ins().jump(self.blocks[&target], &[]);

        self.continue_in(pair);

        let item = self.load(address, 1);
        let rest = self.load(address, 2);

        self.write(first, item);
        self.write(list, rest);
      }
      Instruction::Store(slot) => {
        let value = self.pop();
        self.write(slot, value);
      }
      Instruction::StoreCapture(capture) => {
        let value = self.pop();
        let cell = self.capture(capture);
        self.set_cell(cell, value);
      }
      Instruction::StoreCell(slot) => {
        let value = self.pop();
        let cell = self.read(slot);
        self.set_cell(cell, value);
      }
      Instruction::Supplied(slot) => {
        let value = self.read(slot);
        let supplied = self.is_not(value, self.layout.undefined);
        let value = self.boolean(supplied);
        self.push(value);
      }
      Instruction::TailCall(count) => {
        self.tail_call(count);
      }
      Instruction::Unbox(_) => {
        let cell = self.pop();
        let address = self.address_of(cell);
        let value = self.load(address, 1);
        self.guard_defined(value);
        self.push(value);
      }
      Instruction::Undefine(slot) => {
        let value = self.immediate(self.layout.undefined);
        self.write(slot, value);
      }
      _ => unreachable!("{instruction:?} is interpreted"),
    }
  }

  fn integer(
    &mut self,
    operator: Operator,
    left: Value,
    right: Value,
    slow: Block,
  ) -> Value {
    let [left, right] =
      [left, right].map(|value| self.builder.ins().ishl_imm_u(value, 16));

    let (value, overflow) = match operator {
      Operator::Add => self.builder.ins().sadd_overflow(left, right),
      Operator::Multiply => {
        let left = self.builder.ins().sshr_imm_u(left, 16);
        self.builder.ins().smul_overflow(left, right)
      }
      Operator::Quotient | Operator::Remainder => {
        let left = self.builder.ins().sshr_imm_u(left, 16);
        let right = self.builder.ins().sshr_imm_u(right, 16);

        let positive =
          self
            .builder
            .ins()
            .icmp_imm_s(IntCC::SignedGreaterThan, right, 0);

        let next = self.block();

        self.branch(positive, next, slow);
        self.continue_in(next);

        let remainder = self.builder.ins().srem(left, right);

        let negative =
          self
            .builder
            .ins()
            .icmp_imm_s(IntCC::SignedLessThan, remainder, 0);

        let value = if operator == Operator::Remainder {
          let fixed = self.builder.ins().iadd(remainder, right);
          self.builder.ins().select(negative, fixed, remainder)
        } else {
          let quotient = self.builder.ins().sdiv(left, right);
          let lower = self.builder.ins().iadd_imm_s(quotient, -1);
          self.builder.ins().select(negative, lower, quotient)
        };

        let shifted = self.builder.ins().ishl_imm_u(value, 16);

        return self.tagged(shifted);
      }
      Operator::Subtract => self.builder.ins().ssub_overflow(left, right),
      _ => unreachable!("{operator:?} is not integer arithmetic"),
    };

    let next = self.block();

    self.branch(overflow, slow, next);
    self.continue_in(next);

    self.tagged(value)
  }

  fn intrinsic(&mut self, intrinsic: Intrinsic, operands: &[Value]) -> Value {
    let left = operands[0];

    match intrinsic {
      Intrinsic::Cons => self.cons(operands),
      Intrinsic::Get
      | Intrinsic::GetOr
      | Intrinsic::Length
      | Intrinsic::Put => self.call_leaf(operands, false),
      Intrinsic::Empty => {
        let (pair, _, other) = self.split(left);

        let done = self.block();

        let result = self.builder.append_block_param(done, I64);

        self.continue_in(pair);

        let no = self.immediate(self.layout.no);

        self.builder.ins().jump(done, &[no.into()]);

        self.continue_in(other);

        let value = self.call_leaf(operands, false);

        self.builder.ins().jump(done, &[value.into()]);

        self.continue_in(done);

        result
      }
      Intrinsic::First | Intrinsic::Rest => {
        let object = self.is_tagged(left, self.layout.object);

        self.guard(object);

        let address = self.address_of(left);

        let pair = self.is_kind(address, self.layout.pair);

        self.guard(pair);

        self.load(address, if intrinsic == Intrinsic::First { 1 } else { 2 })
      }
      Intrinsic::Nil => {
        let nil = self.is(left, self.layout.nil);
        self.boolean(nil)
      }
      Intrinsic::Not => {
        let truthy = self.is_truthy(left);
        let no = self.immediate(self.layout.no);
        let yes = self.immediate(self.layout.yes);
        self.builder.ins().select(truthy, no, yes)
      }
    }
  }

  fn is(&mut self, value: Value, bits: u64) -> Value {
    let expected = self.immediate(bits);

    self.builder.ins().icmp(IntCC::Equal, value, expected)
  }

  fn is_float(&mut self, value: Value) -> Value {
    let limit = self.immediate(self.layout.constant << 48);

    self
      .builder
      .ins()
      .icmp(IntCC::UnsignedLessThan, value, limit)
  }

  fn is_kind(&mut self, address: Value, kind: u64) -> Value {
    let header = self.load(address, 0);

    let tag = self.builder.ins().band_imm_u(header, 0xff);

    self
      .builder
      .ins()
      .icmp_imm_u(IntCC::Equal, tag, kind.cast_signed())
  }

  fn is_not(&mut self, value: Value, bits: u64) -> Value {
    let expected = self.immediate(bits);

    self.builder.ins().icmp(IntCC::NotEqual, value, expected)
  }

  fn is_tagged(&mut self, value: Value, tag: u64) -> Value {
    let actual = self.builder.ins().ushr_imm_u(value, 48);

    self
      .builder
      .ins()
      .icmp_imm_u(IntCC::Equal, actual, tag.cast_signed())
  }

  fn is_truthy(&mut self, value: Value) -> Value {
    let no = self.is_not(value, self.layout.no);
    let nil = self.is_not(value, self.layout.nil);

    self.builder.ins().band(no, nil)
  }

  fn leave(&mut self, base: Value, position: Value, prototype: Value) {
    let index = self.index(base);

    self.set_field(offset_of!(Context, base), index);
    self.set_field(offset_of!(Context, position), position);
    self.set_field(offset_of!(Context, prototype), prototype);

    let status = self.immediate(Jit::STEP);

    self.builder.ins().return_(&[status]);
  }

  fn list(&mut self, count: usize) -> Value {
    if count > Self::MAX_ITEMS {
      return self.windowed();
    }

    let rest = self.immediate(self.layout.empty);

    if count == 0 {
      return rest;
    }

    let items = self.top(count);

    let slow = self.block();

    self.pairs(&items, rest, slow, Self::windowed)
  }

  fn load(&mut self, pointer: Value, index: usize) -> Value {
    self.load_at(pointer, Self::word_offset(index))
  }

  fn load_at(&mut self, pointer: Value, offset: i32) -> Value {
    self
      .builder
      .ins()
      .load(I64, MemFlagsData::trusted(), pointer, offset)
  }

  pub(crate) fn new(
    mut builder: FunctionBuilder<'a>,
    source: Source<'a>,
    layout: Layout,
    leaf: *const u8,
    signature: Signature,
    leaf_signature: Signature,
  ) -> Self {
    let Source {
      constants,
      heights,
      id,
      prototypes,
    } = source;

    let prototype = &*prototypes[id];

    let signature = builder.import_signature(signature);

    let leaf_signature = builder.import_signature(leaf_signature);

    let entry = builder.create_block();

    builder.append_block_params_for_function_params(entry);
    builder.switch_to_block(entry);
    builder.seal_block(entry);

    let parameters = builder.block_params(entry).to_vec();

    let exit = builder.create_block();

    builder.append_block_param(exit, I64);
    builder.append_block_param(exit, I64);
    builder.set_cold_block(exit);

    let height = heights.values().max().copied().unwrap_or_default() + 2;

    let size = prototype.locals + height;

    let storage = Storage::new(prototype, size);

    let variables = match storage {
      Storage::Memory => Vec::new(),
      Storage::Registers => {
        (0..size).map(|_| builder.declare_var(I64)).collect()
      }
    };

    Self {
      address: Address::FIRST,
      base: parameters[1],
      blocks: BTreeMap::new(),
      builder,
      constants,
      context: parameters[0],
      departures: Vec::new(),
      exit,
      floats: HashMap::new(),
      height: 0,
      heights,
      id,
      immediates: HashSet::new(),
      integers: HashSet::new(),
      layout,
      leaf,
      leaf_signature,
      prototype,
      prototypes,
      resume: parameters[2],
      resumes: BTreeSet::from([Address::FIRST]),
      saved: HashMap::new(),
      signature,
      size,
      storage,
      stubs: BTreeMap::new(),
      targets: BTreeSet::new(),
      variables,
    }
  }

  fn object(
    &mut self,
    header: u64,
    values: &[Value],
    otherwise: impl FnOnce(&mut Self) -> Value,
  ) -> Value {
    let slow = self.block();

    let header = self.immediate(header);

    let words = iter::once(header)
      .chain(values.iter().copied())
      .collect::<Vec<Value>>();

    self.allocate(
      words.len(),
      slow,
      |this, address| (words, this.pointer(address)),
      otherwise,
    )
  }

  fn offset(bytes: usize) -> i32 {
    i32::try_from(bytes).unwrap()
  }

  fn operand(&mut self, operand: Operand) -> Value {
    match operand {
      Operand::Constant(constant) => self.constant(constant.widen()),
      Operand::Local(slot) => self.read(slot.widen()),
      Operand::Stack => self.pop(),
    }
  }

  fn pairs(
    &mut self,
    items: &[Value],
    rest: Value,
    slow: Block,
    otherwise: impl FnOnce(&mut Self) -> Value,
  ) -> Value {
    self.allocate(
      items.len() * Self::PAIR_SIZE,
      slow,
      |this, address| {
        let header = this.immediate(this.layout.pair);

        items.iter().rev().enumerate().fold(
          (Vec::new(), rest),
          |(mut words, rest), (index, item)| {
            words.extend([header, *item, rest]);

            let offset = i64::try_from(index * Self::PAIR_SIZE).unwrap();

            let address = this.builder.ins().iadd_imm_s(address, offset);

            (words, this.pointer(address))
          },
        )
      },
      otherwise,
    )
  }

  fn pointer(&mut self, address: Value) -> Value {
    let tag = self.immediate(self.layout.object << 48);

    self.builder.ins().bor(address, tag)
  }

  fn pop(&mut self) -> Value {
    self.height -= 1;

    self.get(self.prototype.locals + self.height)
  }

  fn push(&mut self, value: Value) {
    self.set(self.prototype.locals + self.height, value);

    self.height += 1;
  }

  fn read(&mut self, slot: Slot) -> Value {
    self.get(slot.index())
  }

  fn restore(&mut self, address: Address) {
    let first = address == Address::FIRST;

    let live = if first {
      self.prototype.positional
        + usize::from(self.prototype.rest)
        + self.prototype.labels.len()
    } else {
      self.prototype.locals + self.heights[&address]
    };

    match self.storage {
      Storage::Memory if first => {
        let nil = self.immediate(self.layout.nil);

        for index in live..self.prototype.locals {
          self.set(index, nil);
        }
      }
      Storage::Memory => {}
      Storage::Registers => {
        for index in 0..self.size {
          let value = if index < live {
            let value = self.load(self.base, index);
            self.saved.insert(index, value);
            value
          } else {
            self.immediate(self.layout.nil)
          };

          self.set(index, value);
        }
      }
    }
  }

  fn return_value(&mut self, value: Value) {
    self.store_at(value, self.base, Self::CALLEE);

    let height = self.index(self.base);

    self.set_field(offset_of!(Context, roots_length), height);

    let length = self.field(offset_of!(Context, frames_length));
    let floor = self.field(offset_of!(Context, floor));

    let nested = self.builder.ins().icmp(IntCC::NotEqual, length, floor);

    let caller = self.block();
    let finished = self.block();

    self.builder.set_cold_block(finished);

    self.branch(nested, caller, finished);

    self.continue_in(finished);

    let status = self.immediate(Jit::FINISHED);

    self.builder.ins().return_(&[status]);

    self.continue_in(caller);

    let length = self.builder.ins().iadd_imm_s(length, -1);

    self.set_field(offset_of!(Context, frames_length), length);

    let frame = self.frame(length);

    let base = self.load_at(frame, Self::offset(offset_of!(Frame, base)));

    let [position, prototype] =
      [offset_of!(Frame, position), offset_of!(Frame, prototype)].map(
        |offset| {
          self.builder.ins().uload32(
            MemFlagsData::trusted(),
            frame,
            Self::offset(offset),
          )
        },
      );

    let roots = self.field(offset_of!(Context, roots));

    let bytes = self.builder.ins().ishl_imm_u(base, 3);

    let base = self.builder.ins().iadd(roots, bytes);

    let entries = self.field(offset_of!(Context, entries));
    let known = self.field(offset_of!(Context, entries_length));

    let known =
      self
        .builder
        .ins()
        .icmp(IntCC::UnsignedLessThan, prototype, known);

    let compiled = self.block();
    let interpreted = self.block();
    let lookup = self.block();

    self.builder.set_cold_block(interpreted);

    self.branch(known, lookup, interpreted);

    self.continue_in(lookup);

    let entry = self.entry(entries, prototype);

    let code = self.load_at(entry, Self::offset(offset_of!(Entry, code)));

    self.branch(code, compiled, interpreted);

    self.continue_in(interpreted);

    self.leave(base, position, prototype);

    self.continue_in(compiled);

    self.transfer(code, base, position);
  }

  fn save(&mut self, index: usize, value: Value) {
    if self.saved.get(&index) != Some(&value) {
      self.store(value, self.base, index);
      self.saved.insert(index, value);
    }
  }

  fn scan(&mut self) {
    for (address, instruction) in self.prototype.code.entries() {
      if !self.heights.contains_key(&address) {
        continue;
      }

      if Flow::from(*instruction).is_resumed() {
        self.resumes.insert(address.next());
      }

      let Some(target) = instruction.target() else {
        continue;
      };

      match instruction {
        Instruction::Find(_) | Instruction::Handler(_) => {
          self.resumes.insert(target);
        }
        Instruction::Loop(_) => {
          self.resumes.insert(target);
          self.targets.insert(target);
        }
        _ => {
          self.targets.insert(target);
        }
      }
    }

    self
      .resumes
      .retain(|address| self.heights.contains_key(address));

    for address in &self.resumes {
      if *address != Address::FIRST
        && Flow::from(self.prototype.code[address.previous()]) == Flow::Continue
      {
        self.targets.insert(*address);
      }
    }
  }

  fn set(&mut self, index: usize, value: Value) {
    match self.storage {
      Storage::Memory => self.save(index, value),
      Storage::Registers => {
        self.builder.def_var(self.variables[index], value);
      }
    }
  }

  fn set_cell(&mut self, cell: Value, value: Value) {
    let done = self.block();
    let object = self.block();
    let plain = self.block();

    let condition = self.is_tagged(value, self.layout.object);

    self.branch(condition, object, plain);
    self.continue_in(plain);

    let address = self.address_of(cell);

    self.store(value, address, 1);
    self.builder.ins().jump(done, &[]);
    self.continue_in(object);
    self.call_leaf(&[cell, value], false);
    self.builder.ins().jump(done, &[]);
    self.continue_in(done);
  }

  fn set_field(&mut self, offset: usize, value: Value) {
    self.store_at(value, self.context, Self::offset(offset));
  }

  fn set_global(&mut self, index: usize, value: Value) {
    let globals = self.field(offset_of!(Context, globals));

    self.store(value, globals, index);
  }

  fn split(&mut self, list: Value) -> (Block, Value, Block) {
    let object = self.block();
    let other = self.block();
    let pair = self.block();

    let condition = self.is_tagged(list, self.layout.object);

    self.branch(condition, object, other);
    self.continue_in(object);

    let address = self.address_of(list);

    let condition = self.is_kind(address, self.layout.pair);

    self.branch(condition, pair, other);

    (pair, address, other)
  }

  fn step(&mut self) {
    self.flush();

    let position = self.word(self.address.index());
    let length = self.word(self.prototype.locals + self.height);

    self
      .builder
      .ins()
      .jump(self.exit, &[position.into(), length.into()]);
  }

  fn store(&mut self, value: Value, pointer: Value, index: usize) {
    self.store_at(value, pointer, Self::word_offset(index));
  }

  fn store_at(&mut self, value: Value, pointer: Value, offset: i32) {
    self
      .builder
      .ins()
      .store(MemFlagsData::trusted(), value, pointer, offset);
  }

  fn tagged(&mut self, shifted: Value) -> Value {
    let payload = self.builder.ins().ushr_imm_u(shifted, 16);

    let tag = self.immediate(self.layout.integer << 48);

    self.builder.ins().bor(payload, tag)
  }

  fn tail_call(&mut self, count: usize) {
    let entry = self.callee(count);

    let code = self.check(entry, self.base);

    let first = self.prototype.locals + self.height - count - 1;

    let values = (first..=first + count)
      .map(|index| self.get(index))
      .collect::<Vec<Value>>();

    for (index, value) in values.into_iter().enumerate() {
      self.store_at(value, self.base, Self::CALLEE + Self::word_offset(index));
    }

    let start = self.word(0);

    self.transfer(code, self.base, start);
  }

  fn top(&mut self, count: usize) -> Vec<Value> {
    let end = self.prototype.locals + self.height;

    (end - count..end).map(|index| self.get(index)).collect()
  }

  fn transfer(&mut self, code: Value, base: Value, position: Value) {
    self.builder.ins().return_call_indirect(
      self.signature,
      code,
      &[self.context, base, position],
    );
  }

  fn unboxed(&mut self, value: Value) -> Value {
    self.builder.ins().bitcast(F64, MemFlagsData::new(), value)
  }

  fn unless(&mut self, condition: Value, expected: bool, target: Address) {
    let next = self.block();

    let target = self.blocks[&target];

    if expected {
      self.branch(condition, next, target);
    } else {
      self.branch(condition, target, next);
    }

    self.continue_in(next);
  }

  fn widen(&mut self, value: Value) -> Value {
    if let Some(float) = self.floats.get(&value) {
      return *float;
    }

    let done = self.block();

    let result = self.builder.append_block_param(done, F64);

    let float = self.block();
    let other = self.block();

    let condition = self.is_float(value);

    self.branch(condition, float, other);

    self.continue_in(float);

    let unboxed = self.unboxed(value);

    self.builder.ins().jump(done, &[unboxed.into()]);

    self.continue_in(other);

    let integer = self.is_tagged(value, self.layout.integer);

    self.guard(integer);

    let shifted = self.builder.ins().ishl_imm_u(value, 16);
    let integer = self.builder.ins().sshr_imm_u(shifted, 16);
    let converted = self.builder.ins().fcvt_from_sint(F64, integer);

    self.builder.ins().jump(done, &[converted.into()]);

    self.continue_in(done);

    result
  }

  fn windowed(&mut self) -> Value {
    self.flush();
    self.call_leaf(&[], true)
  }

  fn word(&mut self, value: usize) -> Value {
    self.immediate(value as u64)
  }

  fn word_offset(index: usize) -> i32 {
    Self::offset(index * size_of::<u64>())
  }

  fn write(&mut self, slot: Slot, value: Value) {
    self.set(slot.index(), value);
  }
}
