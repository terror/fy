use super::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
  Boolean,
  Float,
  Function,
  Host,
  Integer,
  List,
  Nil,
  String,
}

impl Display for Kind {
  fn fmt(&self, f: &mut Formatter) -> fmt::Result {
    f.write_str(match self {
      Self::Boolean => "boolean",
      Self::Float => "float",
      Self::Function => "function",
      Self::Host => "host value",
      Self::Integer => "integer",
      Self::List => "list",
      Self::Nil => "nil",
      Self::String => "string",
    })
  }
}
