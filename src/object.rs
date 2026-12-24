use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Object<'a> {
  Integer(i64),
  Pair { first: Value, rest: Value },
  String(&'a str),
}
