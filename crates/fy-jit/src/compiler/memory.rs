use super::*;

impl Compiler<'_> {
  pub(super) fn address_of(&mut self, value: Value) -> Value {
    let shifted = self.builder.ins().ishl_imm_u(value, 16);
    let bytes = self.builder.ins().ushr_imm_u(shifted, 13);
    let heap = self.field(offset_of!(Context, heap));

    self.builder.ins().iadd(heap, bytes)
  }

  pub(super) fn assign(&mut self, to: Target, value: Value) {
    match to {
      Target::Local(slot) => self.write(slot.widen(), value),
      Target::Stack => self.push(value),
    }
  }

  pub(super) fn boolean(&mut self, condition: Value) -> Value {
    let no = self.immediate(self.layout.no);
    let yes = self.immediate(self.layout.yes);

    self.builder.ins().select(condition, yes, no)
  }

  pub(super) fn call_leaf(
    &mut self,
    left: Value,
    right: Value,
    windowed: bool,
  ) -> Value {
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
      self.leaf_signature.unwrap(),
      leaf,
      &[self.context, self.base, place, length, left, right],
    );

    let value = self.builder.inst_results(call)[0];

    let succeeded = self.is_not(value, Jit::FAILED);

    self.guard(succeeded);

    value
  }

  pub(super) fn capture(&mut self, capture: CaptureId) -> Value {
    let closure =
      self
        .builder
        .ins()
        .load(I64, MemFlagsData::trusted(), self.base, -8);

    let address = self.address_of(closure);

    self.load(address, 1 + capture.index())
  }

  pub(super) fn constant(&mut self, constant: ConstantId) -> Value {
    let bits = self.constants[constant.index()];

    if self.layout.is_object(bits) {
      let constants = self.field(offset_of!(Context, constants));

      return self.load(constants, constant.index());
    }

    let value = self.immediate(bits);

    if self.layout.is_integer(bits) {
      self.shifted(value);
    } else if self.layout.is_float(bits) {
      self.unboxed(value);
    } else {
      self.immediates.insert(value, bits);
    }

    value
  }

  pub(super) fn consumed(&self) -> usize {
    self.height + 1 - self.heights[&self.address.next()]
  }

  pub(super) fn field(&mut self, offset: usize) -> Value {
    self.builder.ins().load(
      I64,
      MemFlagsData::trusted(),
      self.context,
      i32::try_from(offset).unwrap(),
    )
  }

  pub(super) fn flush(&mut self) {
    for index in 0..self.prototype.locals + self.height {
      let value = self.builder.use_var(self.variables[index]);

      if self.saved.get(&index) != Some(&value) {
        self.store(value, self.base, index);
        self.saved.insert(index, value);
      }
    }
  }

  pub(super) fn global(&mut self, index: usize) -> Value {
    let globals = self.field(offset_of!(Context, globals));

    self.load(globals, index)
  }

  pub(super) fn guard_defined(&mut self, value: Value) {
    let defined = self.is_not(value, self.layout.undefined);

    self.guard(defined);
  }

  pub(super) fn immediate(&mut self, bits: u64) -> Value {
    self.builder.ins().iconst(I64, bits.cast_signed())
  }

  pub(super) fn is(&mut self, value: Value, bits: u64) -> Value {
    let expected = self.immediate(bits);

    self.builder.ins().icmp(IntCC::Equal, value, expected)
  }

  pub(super) fn is_kind(&mut self, address: Value, kind: u64) -> Value {
    let header = self.load(address, 0);

    let tag = self.builder.ins().band_imm_u(header, 0xff);

    self
      .builder
      .ins()
      .icmp_imm_u(IntCC::Equal, tag, kind.cast_signed())
  }

  pub(super) fn is_not(&mut self, value: Value, bits: u64) -> Value {
    let expected = self.immediate(bits);

    self.builder.ins().icmp(IntCC::NotEqual, value, expected)
  }

  pub(super) fn is_tagged(&mut self, value: Value, tag: u64) -> Value {
    let actual = self.builder.ins().ushr_imm_u(value, 48);

    self
      .builder
      .ins()
      .icmp_imm_u(IntCC::Equal, actual, tag.cast_signed())
  }

  pub(super) fn is_truthy(&mut self, value: Value) -> Value {
    let no = self.is_not(value, self.layout.no);
    let nil = self.is_not(value, self.layout.nil);

    self.builder.ins().band(no, nil)
  }

  pub(super) fn load(&mut self, pointer: Value, index: usize) -> Value {
    self.builder.ins().load(
      I64,
      MemFlagsData::trusted(),
      pointer,
      Self::offset(index),
    )
  }

  fn offset(index: usize) -> i32 {
    i32::try_from(index * size_of::<u64>()).unwrap()
  }

  pub(super) fn operand(&mut self, operand: Operand) -> Value {
    match operand {
      Operand::Constant(constant) => self.constant(constant.widen()),
      Operand::Local(slot) => self.read(slot.widen()),
      Operand::Stack => self.pop(),
    }
  }

  pub(super) fn pop(&mut self) -> Value {
    self.height -= 1;

    let index = self.prototype.locals + self.height;

    self.builder.use_var(self.variables[index])
  }

  pub(super) fn push(&mut self, value: Value) {
    let index = self.prototype.locals + self.height;

    self.builder.def_var(self.variables[index], value);

    self.height += 1;
  }

  pub(super) fn read(&mut self, slot: Slot) -> Value {
    self.builder.use_var(self.variables[slot.index()])
  }

  pub(super) fn set_field(&mut self, offset: usize, value: Value) {
    self.builder.ins().store(
      MemFlagsData::trusted(),
      value,
      self.context,
      i32::try_from(offset).unwrap(),
    );
  }

  pub(super) fn set_global(&mut self, index: usize, value: Value) {
    let globals = self.field(offset_of!(Context, globals));

    self.store(value, globals, index);
  }

  pub(super) fn split(&mut self, list: Value) -> (Block, Value, Block) {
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

  pub(super) fn store(&mut self, value: Value, pointer: Value, index: usize) {
    self.builder.ins().store(
      MemFlagsData::trusted(),
      value,
      pointer,
      Self::offset(index),
    );
  }

  pub(super) fn word(&mut self, value: usize) -> Value {
    self.immediate(value as u64)
  }

  pub(super) fn write(&mut self, slot: Slot, value: Value) {
    self.builder.def_var(self.variables[slot.index()], value);
  }
}
