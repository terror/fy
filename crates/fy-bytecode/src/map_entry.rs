use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MapEntry {
  Key(ConstantId),
  Spread,
}
