use super::*;

pub trait Host {
  type Value: Pod;

  fn leaf(
    &mut self,
    prototype: PrototypeId,
    address: Address,
    window: &[u64],
    operands: [u64; 3],
  ) -> Option<u64>;

  fn memory(&mut self) -> Memory<'_>;

  fn registers(&mut self) -> Registers<'_, Self::Value>;
}
