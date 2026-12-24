use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Header {
  Cell,
  Closure { captures: usize, prototype: usize },
  Forward(u64),
  Instance { fields: usize, structure: usize },
  Integer,
  Map(usize),
  Pair,
  Place,
  String(usize),
}

impl Header {
  const CELL: u64 = 5;
  const CLOSURE: u64 = 6;
  const COUNT_BITS: u32 = 24;
  const FORWARD: u64 = 0;
  const INSTANCE: u64 = 7;
  const INTEGER: u64 = 1;
  const MAP: u64 = 8;
  const PAIR: u64 = 2;
  const PLACE: u64 = 3;
  const STRING: u64 = 4;
  const TAG_BITS: u32 = 8;

  pub(crate) fn decode(word: u64) -> Self {
    let payload = word >> Self::TAG_BITS;

    let count =
      usize::try_from(payload & ((1 << Self::COUNT_BITS) - 1)).unwrap();

    let index = usize::try_from(payload >> Self::COUNT_BITS).unwrap();

    match word & ((1 << Self::TAG_BITS) - 1) {
      Self::CELL => Self::Cell,
      Self::CLOSURE => Self::Closure {
        captures: count,
        prototype: index,
      },
      Self::FORWARD => Self::Forward(payload),
      Self::INSTANCE => Self::Instance {
        fields: count,
        structure: index,
      },
      Self::INTEGER => Self::Integer,
      Self::MAP => Self::Map(usize::try_from(payload).unwrap()),
      Self::PAIR => Self::Pair,
      Self::PLACE => Self::Place,
      Self::STRING => Self::String(usize::try_from(payload).unwrap()),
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
      Self::Cell => (Self::CELL, 0),
      Self::Closure {
        captures,
        prototype,
      } => (Self::CLOSURE, indexed(prototype, captures)),
      Self::Forward(address) => (Self::FORWARD, address),
      Self::Instance { fields, structure } => {
        (Self::INSTANCE, indexed(structure, fields))
      }
      Self::Integer => (Self::INTEGER, 0),
      Self::Map(length) => (Self::MAP, u64::try_from(length).unwrap()),
      Self::Pair => (Self::PAIR, 0),
      Self::Place => (Self::PLACE, 0),
      Self::String(length) => (Self::STRING, u64::try_from(length).unwrap()),
    };

    payload << Self::TAG_BITS | tag
  }

  pub(crate) fn is_pair(word: u64) -> bool {
    word & ((1 << Self::TAG_BITS) - 1) == Self::PAIR
  }

  pub(crate) fn size(self) -> usize {
    1 + match self {
      Self::Cell | Self::Integer => 1,
      Self::Closure { captures, .. } => captures,
      Self::Forward(_) => unreachable!("forwarded objects are never sized"),
      Self::Instance { fields, .. } => fields,
      Self::Map(length) => length,
      Self::Pair | Self::Place => 2,
      Self::String(length) => length.div_ceil(size_of::<u64>()),
    }
  }

  pub(crate) fn values(self) -> usize {
    match self {
      Self::Cell | Self::Place => 1,
      Self::Closure { captures, .. } => captures,
      Self::Forward(_) | Self::Integer | Self::String(_) => 0,
      Self::Instance { fields, .. } => fields,
      Self::Map(length) => length,
      Self::Pair => 2,
    }
  }
}

impl From<Object<'_>> for Header {
  fn from(object: Object) -> Self {
    match object {
      Object::Cell(_) => Self::Cell,
      Object::Closure {
        captures,
        prototype,
      } => Self::Closure {
        captures: captures.len(),
        prototype,
      },
      Object::Instance { fields, structure } => Self::Instance {
        fields: fields.len(),
        structure,
      },
      Object::Integer(_) => Self::Integer,
      Object::Map(values) => Self::Map(values.len()),
      Object::Pair { .. } => Self::Pair,
      Object::Place { .. } => Self::Place,
      Object::String(string) => Self::String(string.len()),
    }
  }
}
