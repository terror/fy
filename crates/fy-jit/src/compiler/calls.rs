use super::*;

impl Compiler<'_> {
  pub(super) fn call(&mut self, count: usize) {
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

  fn callee(&mut self, count: usize) -> Value {
    let index = self.prototype.locals + self.height - count - 1;

    let function = self.builder.use_var(self.variables[index]);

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

  fn check(&mut self, entry: Value, base: Value) -> Value {
    let index = self.index(base);
    let limit = self.field(offset_of!(Context, roots_limit));
    let size = self.load_at(entry, Self::offset(offset_of!(Entry, size)));

    let end = self.builder.ins().iadd(index, size);

    let fits = self.builder.ins().icmp(IntCC::UnsignedLessThan, end, limit);

    self.guard(fits);

    self.load_at(entry, Self::offset(offset_of!(Entry, code)))
  }

  fn entry(&mut self, entries: Value, prototype: Value) -> Value {
    let bytes = self
      .builder
      .ins()
      .imul_imm_s(prototype, i64::try_from(size_of::<Entry>()).unwrap());

    self.builder.ins().iadd(entries, bytes)
  }

  fn frame(&mut self, index: Value) -> Value {
    let frames = self.field(offset_of!(Context, frames));

    let bytes = self
      .builder
      .ins()
      .imul_imm_s(index, i64::try_from(size_of::<Frame>()).unwrap());

    self.builder.ins().iadd(frames, bytes)
  }

  fn half(&mut self, value: usize) -> Value {
    self
      .builder
      .ins()
      .iconst(I32, i64::try_from(value).unwrap())
  }

  pub(super) fn return_value(&mut self, value: Value) {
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

    self.leave(base, position, prototype, None);

    self.continue_in(compiled);

    self.transfer(code, base, position);
  }

  pub(super) fn tail_call(&mut self, count: usize) {
    let entry = self.callee(count);

    let code = self.check(entry, self.base);

    let first = self.prototype.locals + self.height - count - 1;

    let values = (first..=first + count)
      .map(|index| self.builder.use_var(self.variables[index]))
      .collect::<Vec<Value>>();

    for (index, value) in values.into_iter().enumerate() {
      self.store_at(value, self.base, Self::CALLEE + Self::word_offset(index));
    }

    let start = self.word(0);

    self.transfer(code, self.base, start);
  }

  fn transfer(&mut self, code: Value, base: Value, position: Value) {
    self.builder.ins().return_call_indirect(
      self.signature,
      code,
      &[self.context, base, position],
    );
  }
}
