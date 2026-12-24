use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Object<'a> {
  Cell(Value),
  Closure {
    captures: &'a [Value],
    prototype: usize,
  },
  Instance {
    fields: &'a [Value],
    structure: usize,
  },
  Integer(i64),
  Map(&'a [Value]),
  Pair {
    first: Value,
    rest: Value,
  },
  Place {
    name: usize,
    parent: Value,
  },
  String(&'a str),
}
