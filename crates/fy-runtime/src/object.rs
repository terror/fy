use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Object<'a> {
  Cell(Value),
  Closure {
    captures: &'a [Value],
    prototype: usize,
  },
  Entry {
    key: Value,
    sequence: u64,
    value: Value,
  },
  Instance {
    fields: &'a [Value],
    structure: usize,
  },
  Integer(i64),
  Map(&'a [Value]),
  Node {
    bitmap: u32,
    children: &'a [Value],
  },
  Pair {
    first: Value,
    rest: Value,
  },
  Place {
    name: usize,
    parent: Value,
  },
  String(&'a str),
  Trie {
    length: usize,
    next: u64,
    root: Value,
  },
}
