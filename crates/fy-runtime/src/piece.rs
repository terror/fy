use super::*;

pub(crate) enum Piece {
  Rest(Value),
  Text(&'static str),
  Value { quoted: bool, value: Value },
  Word(String),
}
