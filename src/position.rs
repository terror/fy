#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Position {
  First,
  Last,
  Middle { forced: bool },
}
