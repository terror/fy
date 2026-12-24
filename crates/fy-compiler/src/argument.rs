#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Argument {
  Label(usize),
  Positional,
  Spread,
}
