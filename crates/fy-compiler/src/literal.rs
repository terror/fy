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
