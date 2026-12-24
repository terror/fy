use super::*;

#[derive(Clone, Copy, Debug)]
pub enum Operand {
  Constant(Short<ConstantId>),
  Local(Short<Slot>),
  Stack,
}
