use super::*;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum DatumKind {
  Accessor(String),
  Arm {
    pattern: Box<Datum>,
    result: Box<Datum>,
  },
  Boolean(bool),
  Ellipsis,
  Float(f64),
  Form(Vec<Datum>),
  Integer(i64),
  List(Vec<Datum>),
  Map(Vec<Datum>),
  Nil,
  Pair {
    key: Key,
    label: Span,
    value: Option<Box<Datum>>,
  },
  Path {
    fields: Vec<String>,
    object: Box<Datum>,
  },
  Prefixed {
    datum: Box<Datum>,
    prefix: Prefix,
  },
  Spread(Box<Datum>),
  String(Vec<Segment>),
  Symbol(String),
}
