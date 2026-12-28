use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Header {
  Cell {
    remembered: bool,
  },
  Closure {
    captures: usize,
    prototype: PrototypeId,
  },
  Entry,
  Forward(u64),
  Instance {
    fields: usize,
    structure: StructureId,
  },
  Integer,
  Map(usize),
  Node {
    bitmap: u32,
    children: usize,
  },
  Pair,
  Place,
  String(usize),
  Trie,
}

impl Header {
  pub(crate) const CELL: u64 = 5;
  pub(crate) const CELL_SIZE: usize = 2;
  pub(crate) const CLOSURE: u64 = 6;
  const COUNT_BITS: u32 = 24;
  const ENTRY: u64 = 9;
  const FORWARD: u64 = 0;
  pub(crate) const INSTANCE: u64 = 7;
  const INTEGER: u64 = 1;
  const MAP: u64 = 8;
  const NODE: u64 = 10;
  pub(crate) const PAIR: u64 = 2;
  const PLACE: u64 = 3;
  pub(crate) const STALE: u64 = 0;
  const STRING: u64 = 4;
  const TAG_BITS: u32 = 8;
  const TRIE: u64 = 11;

  pub(crate) fn decode(word: u64) -> Self {
    let payload = word >> Self::TAG_BITS;

    let count =
      usize::try_from(payload & ((1 << Self::COUNT_BITS) - 1)).unwrap();

    let index = usize::try_from(payload >> Self::COUNT_BITS).unwrap();

    match word & ((1 << Self::TAG_BITS) - 1) {
      Self::CELL => Self::Cell {
        remembered: payload != 0,
      },
      Self::CLOSURE => Self::Closure {
        captures: count,
        prototype: PrototypeId::new(index),
      },
      Self::ENTRY => Self::Entry,
      Self::FORWARD => Self::Forward(payload),
      Self::INSTANCE => Self::Instance {
        fields: count,
        structure: StructureId::new(index),
      },
      Self::INTEGER => Self::Integer,
      Self::MAP => Self::Map(usize::try_from(payload).unwrap()),
      Self::NODE => Self::Node {
        bitmap: u32::try_from(index).unwrap(),
        children: count,
      },
      Self::PAIR => Self::Pair,
      Self::PLACE => Self::Place,
      Self::STRING => Self::String(usize::try_from(payload).unwrap()),
      Self::TRIE => Self::Trie,
      tag => unreachable!("unknown object tag {tag}"),
    }
  }

  pub(crate) fn encode(self) -> u64 {
    let indexed = |index: usize, count: usize| {
      assert!(count < 1 << Self::COUNT_BITS);

      u64::try_from(index).unwrap() << Self::COUNT_BITS
        | u64::try_from(count).unwrap()
    };

    let (tag, payload) = match self {
      Self::Cell { remembered } => (Self::CELL, u64::from(remembered)),
      Self::Closure {
        captures,
        prototype,
      } => (Self::CLOSURE, indexed(prototype.index(), captures)),
      Self::Entry => (Self::ENTRY, 0),
      Self::Forward(address) => (Self::FORWARD, address),
      Self::Instance { fields, structure } => {
        (Self::INSTANCE, indexed(structure.index(), fields))
      }
      Self::Integer => (Self::INTEGER, 0),
      Self::Map(length) => (Self::MAP, u64::try_from(length).unwrap()),
      Self::Node { bitmap, children } => (
        Self::NODE,
        indexed(usize::try_from(bitmap).unwrap(), children),
      ),
      Self::Pair => (Self::PAIR, 0),
      Self::Place => (Self::PLACE, 0),
      Self::String(length) => (Self::STRING, u64::try_from(length).unwrap()),
      Self::Trie => (Self::TRIE, 0),
    };

    payload << Self::TAG_BITS | tag
  }

  pub(crate) fn is_pair(word: u64) -> bool {
    word & ((1 << Self::TAG_BITS) - 1) == Self::PAIR
  }

  pub(crate) fn size(self) -> usize {
    1 + match self {
      Self::Cell { .. } | Self::Integer => 1,
      Self::Closure { captures, .. } => captures,
      Self::Entry | Self::Trie => 3,
      Self::Forward(_) => unreachable!("stale value"),
      Self::Instance { fields, .. } => fields,
      Self::Map(length) => length,
      Self::Node { children, .. } => children,
      Self::Pair | Self::Place => 2,
      Self::String(length) => length.div_ceil(size_of::<u64>()),
    }
  }

  pub(crate) fn values(self) -> usize {
    match self {
      Self::Cell { .. } | Self::Place | Self::Trie => 1,
      Self::Closure { captures, .. } => captures,
      Self::Forward(_) | Self::Integer | Self::String(_) => 0,
      Self::Instance { fields, .. } => fields,
      Self::Map(length) => length,
      Self::Node { children, .. } => children,
      Self::Entry | Self::Pair => 2,
    }
  }
}

impl From<Object<'_>> for Header {
  fn from(object: Object) -> Self {
    match object {
      Object::Cell(_) => Self::Cell { remembered: false },
      Object::Closure {
        captures,
        prototype,
      } => Self::Closure {
        captures: captures.len(),
        prototype,
      },
      Object::Entry { .. } => Self::Entry,
      Object::Instance { fields, structure } => Self::Instance {
        fields: fields.len(),
        structure,
      },
      Object::Integer(_) => Self::Integer,
      Object::Map(values) => Self::Map(values.len()),
      Object::Node { bitmap, children } => Self::Node {
        bitmap,
        children: children.len(),
      },
      Object::Pair { .. } => Self::Pair,
      Object::Place { .. } => Self::Place,
      Object::String(string) => Self::String(string.len()),
      Object::Trie { .. } => Self::Trie,
    }
  }
}
