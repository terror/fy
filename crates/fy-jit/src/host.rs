use super::*;

pub trait Host {
  type Value: Pod;

  fn leaf(
    &mut self,
    prototype: PrototypeId,
    address: Address,
    window: &[u64],
    operands: [u64; 2],
  ) -> Option<u64>;

  fn registers(&mut self) -> Registers<'_, Self::Value>;
}
