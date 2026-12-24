use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Object<'a> {
  Integer(i64),
  Pair { first: Value, rest: Value },
  Place { name: usize, parent: Value },
  String(&'a str),
}
