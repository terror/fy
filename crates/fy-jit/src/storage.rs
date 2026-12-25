use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Storage {
  Memory,
  Registers,
}

impl Storage {
  const LIMIT: usize = 1 << 9;

  pub(crate) fn new(prototype: &Prototype, size: usize) -> Self {
    if size.saturating_mul(prototype.code.len()) > Self::LIMIT {
      Self::Memory
    } else {
      Self::Registers
    }
  }
}
