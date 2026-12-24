use super::*;

pub(crate) enum Piece {
  Text(&'static str),
  Value { quoted: bool, value: Value },
  Word(String),
}
