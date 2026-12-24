use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Header {
  Forward(u64),
  Integer,
  Pair,
  Place,
  String(usize),
}

impl Header {
  const FORWARD: u64 = 0;
  const INTEGER: u64 = 1;
  const PAIR: u64 = 2;
  const PLACE: u64 = 3;
  const STRING: u64 = 4;
  const TAG_BITS: u32 = 8;

  pub(crate) fn decode(word: u64) -> Self {
    let payload = word >> Self::TAG_BITS;

    match word & ((1 << Self::TAG_BITS) - 1) {
      Self::FORWARD => Self::Forward(payload),
      Self::INTEGER => Self::Integer,
      Self::PAIR => Self::Pair,
      Self::PLACE => Self::Place,
      Self::STRING => Self::String(usize::try_from(payload).unwrap()),
      tag => unreachable!("unknown object tag {tag}"),
    }
  }

  pub(crate) fn encode(self) -> u64 {
    let (tag, payload) = match self {
      Self::Forward(address) => (Self::FORWARD, address),
      Self::Integer => (Self::INTEGER, 0),
      Self::Pair => (Self::PAIR, 0),
      Self::Place => (Self::PLACE, 0),
      Self::String(length) => (Self::STRING, u64::try_from(length).unwrap()),
    };

    payload << Self::TAG_BITS | tag
  }

  pub(crate) fn size(self) -> usize {
    1 + match self {
      Self::Forward(_) => unreachable!("forwarded objects are never sized"),
      Self::Integer => 1,
      Self::Pair | Self::Place => 2,
      Self::String(length) => length.div_ceil(size_of::<u64>()),
    }
  }

  pub(crate) fn values(self) -> usize {
    match self {
      Self::Forward(_) | Self::Integer | Self::String(_) => 0,
      Self::Pair => 2,
      Self::Place => 1,
    }
  }
}

impl From<Object<'_>> for Header {
  fn from(object: Object) -> Self {
    match object {
      Object::Integer(_) => Self::Integer,
      Object::Pair { .. } => Self::Pair,
      Object::Place { .. } => Self::Place,
      Object::String(string) => Self::String(string.len()),
    }
  }
}
