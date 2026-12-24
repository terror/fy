use super::*;

#[derive(Debug, PartialEq, Snafu)]
#[snafu(context(suffix(false)), visibility(pub(crate)))]
pub(crate) enum VerifyError {
  #[snafu(display("execution continues past the last instruction"))]
  End,
  #[snafu(display("a handler is closed that was never opened"))]
  Handler { address: Address },
  #[snafu(display("paths meet with different stacks or handlers"))]
  Merge { address: Address },
  #[snafu(display("a slot is outside of the frame"))]
  SlotRange { address: Address, slot: Slot },
  #[snafu(display("a slot is read before it is written"))]
  SlotRead { address: Address, slot: Slot },
  #[snafu(display("more values are taken than the stack holds"))]
  Stack { address: Address },
  #[snafu(display("an instruction refers to a missing table entry"))]
  Table { address: Address },
}
