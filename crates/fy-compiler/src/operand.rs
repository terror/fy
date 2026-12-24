#[derive(Clone, Copy, Debug)]
pub enum Operand {
  Constant(u16),
  Local(u16),
  Stack,
}
