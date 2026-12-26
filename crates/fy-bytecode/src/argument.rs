use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Argument {
  Label(NameId),
  Positional,
  Spread,
}
