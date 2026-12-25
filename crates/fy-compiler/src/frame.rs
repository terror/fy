use super::*;

#[derive(Clone, Copy, Debug)]
pub struct Frame {
  pub base: usize,
  pub position: Address,
  pub prototype: PrototypeId,
}
