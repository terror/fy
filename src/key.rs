#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(crate) enum Key {
  Integer(i64),
  String(String),
  Symbol(String),
}
