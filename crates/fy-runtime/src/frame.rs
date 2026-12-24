use super::*;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Frame {
  pub(crate) base: usize,
  pub(crate) position: Address,
  pub(crate) prototype: PrototypeId,
}
