use super::*;

#[derive(Clone, Debug, PartialEq)]
pub enum Literal {
  Accessor(NameId),
  Boolean(bool),
  Float(f64),
  Integer(i64),
  List(Vec<Self>),
  Map(Vec<(Self, Self)>),
  Nil,
  String(String),
  Structure(StructureId),
  Symbol(NameId),
}

impl From<&Key> for Literal {
  fn from(key: &Key) -> Self {
    match key {
      Key::Integer(key) => Self::Integer(*key),
      Key::String(key) => Self::String(key.clone()),
      Key::Symbol(key) => Self::String(key.text.clone()),
    }
  }
}
