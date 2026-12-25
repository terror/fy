use super::*;

pub(crate) struct Bridge<'a> {
  pub(crate) vm: &'a mut Vm,
}

impl Host for Bridge<'_> {
  type Value = Value;

  fn leaf(
    &mut self,
    prototype: PrototypeId,
    address: Address,
    window: &[u64],
    [left, right]: [u64; 2],
  ) -> Option<u64> {
    let instruction = self.vm.store.prototypes[prototype].code[address];

    self
      .vm
      .try_leaf(
        instruction,
        bytemuck::cast_slice(window),
        Value::from_bits(left),
        Value::from_bits(right),
      )
      .map(Value::bits)
  }

  fn registers(&mut self) -> Registers<'_, Value> {
    let (base, heap) = self.vm.store.heap.words();

    Registers {
      base,
      constants: self.vm.store.constants.iter().as_slice(),
      frames: &mut self.vm.frames,
      frames_limit: Vm::MAX_FRAMES,
      globals: self.vm.store.globals.iter_mut().into_slice(),
      heap,
      roots: &mut self.vm.store.roots,
      roots_limit: Vm::MAX_ROOTS,
    }
  }
}
