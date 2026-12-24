use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Value(u64);

impl Value {
  const CONSTANT: u64 = 0xfff8;
  pub(crate) const EMPTY_LIST: Self = Self::pack(Self::CONSTANT, 0);
  pub(crate) const FALSE: Self = Self::pack(Self::CONSTANT, 1);
  const FUNCTION: u64 = 0xfffb;
  const INTEGER: u64 = 0xfff9;
  const NAN: u64 = 0x7ff8 << Self::PAYLOAD_BITS;
  pub(crate) const NIL: Self = Self::pack(Self::CONSTANT, 2);
  const OBJECT: u64 = 0xfffa;
  const PAYLOAD_BITS: u32 = 48;
  pub(crate) const PAYLOAD_MAX: u64 = (1 << Self::PAYLOAD_BITS) - 1;
  const SLOT: u64 = 0xfffc;
  pub(crate) const TRUE: Self = Self::pack(Self::CONSTANT, 3);

  pub(crate) fn bits(self) -> u64 {
    self.0
  }

  pub(crate) fn boolean(value: bool) -> Self {
    if value { Self::TRUE } else { Self::FALSE }
  }

  pub(crate) fn float(value: f64) -> Self {
    if value.is_nan() {
      Self(Self::NAN)
    } else {
      Self(value.to_bits())
    }
  }

  pub(crate) fn from_bits(bits: u64) -> Self {
    Self(bits)
  }

  pub(crate) fn function(index: usize) -> Self {
    Self::pack(Self::FUNCTION, u64::try_from(index).unwrap())
  }

  pub(crate) fn integer(value: i64) -> Option<Self> {
    let packed =
      Self::pack(Self::INTEGER, value.cast_unsigned() & Self::PAYLOAD_MAX);

    (packed.unpack() == Unpacked::Integer(value)).then_some(packed)
  }

  pub(crate) fn object(address: u64) -> Self {
    assert!(address <= Self::PAYLOAD_MAX);

    Self::pack(Self::OBJECT, address)
  }

  const fn pack(tag: u64, payload: u64) -> Self {
    Self(tag << Self::PAYLOAD_BITS | payload)
  }

  pub(crate) fn slot(name: usize) -> Self {
    Self::pack(Self::SLOT, u64::try_from(name).unwrap())
  }

  pub(crate) fn unpack(self) -> Unpacked {
    let payload = self.0 & Self::PAYLOAD_MAX;

    match self.0 >> Self::PAYLOAD_BITS {
      Self::CONSTANT => match self {
        Self::EMPTY_LIST => Unpacked::EmptyList,
        Self::FALSE => Unpacked::Boolean(false),
        Self::NIL => Unpacked::Nil,
        Self::TRUE => Unpacked::Boolean(true),
        _ => unreachable!("constant payloads are fixed"),
      },
      Self::FUNCTION => Unpacked::Function(usize::try_from(payload).unwrap()),
      Self::INTEGER => {
        let shift = u64::BITS - Self::PAYLOAD_BITS;

        Unpacked::Integer((payload << shift).cast_signed() >> shift)
      }
      Self::OBJECT => Unpacked::Object(payload),
      Self::SLOT => Unpacked::Slot(usize::try_from(payload).unwrap()),
      _ => Unpacked::Float(f64::from_bits(self.0)),
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn integers_outside_payload_are_not_packed() {
    assert_eq!(Value::integer(1 << 47), None);
    assert_eq!(Value::integer((-1 << 47) - 1), None);
  }

  #[test]
  fn nan_does_not_collide_with_tags() {
    assert_eq!(
      Value::float(f64::from_bits(u64::MAX)).bits(),
      0x7ff8_0000_0000_0000
    );
  }

  #[test]
  fn round_trip() {
    #[track_caller]
    fn case(value: Value, expected: Unpacked) {
      assert_eq!(value.unpack(), expected);
    }

    case(Value::EMPTY_LIST, Unpacked::EmptyList);
    case(Value::NIL, Unpacked::Nil);
    case(Value::boolean(false), Unpacked::Boolean(false));
    case(Value::boolean(true), Unpacked::Boolean(true));
    case(Value::float(-1.5), Unpacked::Float(-1.5));
    case(
      Value::float(f64::NEG_INFINITY),
      Unpacked::Float(f64::NEG_INFINITY),
    );
    case(Value::function(1), Unpacked::Function(1));
    case(
      Value::integer((1 << 47) - 1).unwrap(),
      Unpacked::Integer((1 << 47) - 1),
    );
    case(
      Value::integer(-1 << 47).unwrap(),
      Unpacked::Integer(-1 << 47),
    );
    case(
      Value::object(Value::PAYLOAD_MAX),
      Unpacked::Object(Value::PAYLOAD_MAX),
    );
    case(Value::slot(1), Unpacked::Slot(1));
  }
}
