#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum Key {
  Integer(i64),
  String(String),
  Symbol(String),
}
