use super::*;

#[derive(Clone, Debug, PartialEq)]
pub enum Segment {
  Hole(Datum),
  Text(String),
}
