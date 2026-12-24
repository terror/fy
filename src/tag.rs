#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Tag {
  Ampersand,
  Arm,
  Arrow,
  Datum,
  Ellipsis,
  Error,
  Label,
  Trivia,
}
