use super::*;

#[derive(Debug)]
#[must_use]
pub(crate) struct Jump(Address);

impl Jump {
  pub(crate) fn address(self) -> Address {
    self.0
  }

  pub(crate) fn new(address: Address) -> Self {
    Self(address)
  }
}
