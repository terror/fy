use super::*;

#[derive(Clone, Copy)]
pub(crate) enum Term {
  Constant(ConstantId),
  Slot(Slot),
}
