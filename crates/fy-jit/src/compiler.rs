use super::*;

mod arithmetic;
mod calls;
mod memory;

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

  fn branch(&mut self, condition: Value, then: Block, otherwise: Block) {
    self
      .builder
      .ins()
      .brif(condition, then, &[], otherwise, &[]);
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

  fn forget(&mut self) {
    self.floats.clear();
    self.immediates.clear();
    self.integers.clear();
    self.saved.clear();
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

  fn index(&mut self, pointer: Value) -> Value {
    let roots = self.field(offset_of!(Context, roots));

    let bytes = self.builder.ins().isub(pointer, roots);

    self.builder.ins().ushr_imm_u(bytes, 3)
  }

  fn instruction(&mut self, instruction: Instruction) {
    match instruction {
      Instruction::Access(_)
      | Instruction::IsList
      | Instruction::IsMap
      | Instruction::Test(_) => {
        let value = self.pop();
        let result = self.call_leaf(value, value, false);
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
        let cell = self.call_leaf(value, value, false);
        self.write(slot, cell);
      }
      Instruction::Closure(_) => {
        self.flush();
        let closure = self.call_leaf(self.base, self.base, true);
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
      Instruction::Instance(_) | Instruction::List(_) => {
        self.flush();

        let count = self.consumed();

        let value = self.call_leaf(self.base, self.base, true);

        self.height -= count;

        self.push(value);
      }
      Instruction::Intrinsic {
        intrinsic,
        left,
        right,
        to,
      } => {
        let right = (intrinsic.arity() == 2).then(|| self.operand(right));
        let left = self.operand(left);
        let value = self.intrinsic(intrinsic, left, right);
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
      Instruction::JumpIfFalse { operand, target } => {
        let value = self.operand(operand);
        let truthy = self.is_truthy(value);
        self.unless(truthy, target);
      }
      Instruction::JumpUnless {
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

        self.unless(condition, target);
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
        self.call_leaf(cell, value, false);
      }
      Instruction::StoreCell(slot) => {
        let value = self.pop();
        let cell = self.read(slot);
        self.call_leaf(cell, value, false);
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

  fn intrinsic(
    &mut self,
    intrinsic: Intrinsic,
    left: Value,
    right: Option<Value>,
  ) -> Value {
    match intrinsic {
      Intrinsic::Cons | Intrinsic::Get | Intrinsic::Length => {
        self.call_leaf(left, right.unwrap_or(left), false)
      }
      Intrinsic::Empty => {
        let (pair, _, other) = self.split(left);

        let done = self.block();

        let result = self.builder.append_block_param(done, I64);

        self.continue_in(pair);

        let no = self.immediate(self.layout.no);

        self.builder.ins().jump(done, &[no.into()]);

        self.continue_in(other);

        let value = self.call_leaf(left, left, false);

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

  fn leave(&mut self, base: Value, position: Value, prototype: Value) {
    let index = self.index(base);

    self.set_field(offset_of!(Context, base), index);
    self.set_field(offset_of!(Context, position), position);
    self.set_field(offset_of!(Context, prototype), prototype);

    let status = self.immediate(Jit::STEP);

    self.builder.ins().return_(&[status]);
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
      prototype,
    } = source;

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

  fn step(&mut self) {
    self.flush();

    let position = self.word(self.address.index());
    let length = self.word(self.prototype.locals + self.height);

    self
      .builder
      .ins()
      .jump(self.exit, &[position.into(), length.into()]);
  }

  fn unless(&mut self, condition: Value, target: Address) {
    let next = self.block();

    self.branch(condition, next, self.blocks[&target]);
    self.continue_in(next);
  }
}
