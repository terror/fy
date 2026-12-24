use super::*;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Segment {
  Hole(Datum),
  Text(String),
}
