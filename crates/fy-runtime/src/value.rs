use super::*;

#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(transparent)]
pub(crate) struct Value(u64);

impl Value {
  const ACCESSOR: u64 = 0xfffe;
  const CONSTANT: u64 = 0xfff8;
  pub(crate) const EMPTY_LIST: Self = Self::pack(Self::CONSTANT, 0);
  pub(crate) const FALSE: Self = Self::pack(Self::CONSTANT, 1);
  const FUNCTION: u64 = 0xfffb;
  const INTEGER: u64 = 0xfff9;
  #[cfg(feature = "jit")]
  pub(crate) const LAYOUT: Layout = Layout {
    cell: Header::CELL,
    closure: Header::CLOSURE,
    constant: Self::CONSTANT,
    empty: Self::EMPTY_LIST.0,
    instance: Header::INSTANCE,
    integer: Self::INTEGER,
    nan: Self::NAN,
    nil: Self::NIL.0,
    no: Self::FALSE.0,
    object: Self::OBJECT,
    pair: Header::PAIR,
    undefined: Self::UNDEFINED.0,
    yes: Self::TRUE.0,
  };
  const NAN: u64 = 0x7ff8 << Self::PAYLOAD_BITS;
  pub(crate) const NIL: Self = Self::pack(Self::CONSTANT, 2);
  const OBJECT: u64 = 0xfffa;
  const PAYLOAD_BITS: u32 = 48;
  pub(crate) const PAYLOAD_MAX: u64 = (1 << Self::PAYLOAD_BITS) - 1;
  const SLOT: u64 = 0xfffc;
  const STRUCTURE: u64 = 0xffff;
  const SYMBOL: u64 = 0xfffd;
  pub(crate) const TRUE: Self = Self::pack(Self::CONSTANT, 3);
  pub(crate) const UNDEFINED: Self = Self::pack(Self::CONSTANT, 4);

  pub(crate) fn accessor(name: NameId) -> Self {
    Self::pack_id(Self::ACCESSOR, name)
  }

  pub(crate) fn address(self) -> u64 {
    let Some(address) = self.as_object() else {
      unreachable!("{:?} is not an object", self.unpack());
    };

    address
  }

  pub(crate) fn as_float(self) -> Option<f64> {
    (self.0 >> Self::PAYLOAD_BITS < Self::CONSTANT)
      .then(|| f64::from_bits(self.0))
  }

  pub(crate) fn as_integer(self) -> Option<i64> {
    let shift = u64::BITS - Self::PAYLOAD_BITS;

    (self.0 >> Self::PAYLOAD_BITS == Self::INTEGER)
      .then(|| (self.0 << shift).cast_signed() >> shift)
  }

  pub(crate) fn as_object(self) -> Option<u64> {
    (self.0 >> Self::PAYLOAD_BITS == Self::OBJECT)
      .then_some(self.0 & Self::PAYLOAD_MAX)
  }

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

  pub(crate) fn function(function: FunctionId) -> Self {
    Self::pack_id(Self::FUNCTION, function)
  }

  pub(crate) fn integer(value: i64) -> Option<Self> {
    let shift = u64::BITS - Self::PAYLOAD_BITS;

    (value << shift >> shift == value).then(|| {
      Self::pack(Self::INTEGER, value.cast_unsigned() & Self::PAYLOAD_MAX)
    })
  }

  pub(crate) fn is_immediate(self) -> bool {
    let tag = self.0 >> Self::PAYLOAD_BITS;

    tag >= Self::CONSTANT && !matches!(tag, Self::INTEGER | Self::OBJECT)
  }

  pub(crate) fn is_truthy(self) -> bool {
    self != Self::FALSE && self != Self::NIL
  }

  pub(crate) fn object(address: u64) -> Self {
    assert!(address <= Self::PAYLOAD_MAX);

    Self::pack(Self::OBJECT, address)
  }

  const fn pack(tag: u64, payload: u64) -> Self {
    Self(tag << Self::PAYLOAD_BITS | payload)
  }

  fn pack_id(tag: u64, id: impl Id) -> Self {
    Self::pack(tag, u64::try_from(id.index()).unwrap())
  }

  pub(crate) fn slot(name: NameId) -> Self {
    Self::pack_id(Self::SLOT, name)
  }

  pub(crate) fn structure(structure: StructureId) -> Self {
    Self::pack_id(Self::STRUCTURE, structure)
  }

  pub(crate) fn symbol(name: NameId) -> Self {
    Self::pack_id(Self::SYMBOL, name)
  }

  pub(crate) fn unpack(self) -> Unpacked {
    let payload = self.0 & Self::PAYLOAD_MAX;

    match self.0 >> Self::PAYLOAD_BITS {
      Self::ACCESSOR => Unpacked::Accessor(Self::unpack_id(payload)),
      Self::CONSTANT => match self {
        Self::EMPTY_LIST => Unpacked::EmptyList,
        Self::FALSE => Unpacked::Boolean(false),
        Self::NIL => Unpacked::Nil,
        Self::TRUE => Unpacked::Boolean(true),
        Self::UNDEFINED => Unpacked::Undefined,
        _ => unreachable!("constant payloads are fixed"),
      },
      Self::FUNCTION => Unpacked::Function(Self::unpack_id(payload)),
      Self::INTEGER => {
        let shift = u64::BITS - Self::PAYLOAD_BITS;

        Unpacked::Integer((payload << shift).cast_signed() >> shift)
      }
      Self::OBJECT => Unpacked::Object(payload),
      Self::SLOT => Unpacked::Slot(Self::unpack_id(payload)),
      Self::STRUCTURE => Unpacked::Structure(Self::unpack_id(payload)),
      Self::SYMBOL => Unpacked::Symbol(Self::unpack_id(payload)),
      _ => Unpacked::Float(f64::from_bits(self.0)),
    }
  }

  #[expect(clippy::cast_possible_truncation)]
  fn unpack_id<I: Id>(payload: u64) -> I {
    I::from_bits(payload as u32)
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
    case(Value::UNDEFINED, Unpacked::Undefined);
    case(
      Value::accessor(NameId::new(1)),
      Unpacked::Accessor(NameId::new(1)),
    );
    case(Value::boolean(false), Unpacked::Boolean(false));
    case(Value::boolean(true), Unpacked::Boolean(true));
    case(Value::float(-1.5), Unpacked::Float(-1.5));
    case(
      Value::float(f64::NEG_INFINITY),
      Unpacked::Float(f64::NEG_INFINITY),
    );
    case(
      Value::function(FunctionId::new(1)),
      Unpacked::Function(FunctionId::new(1)),
    );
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
    case(Value::slot(NameId::new(1)), Unpacked::Slot(NameId::new(1)));
    case(
      Value::structure(StructureId::new(1)),
      Unpacked::Structure(StructureId::new(1)),
    );
    case(
      Value::symbol(NameId::new(1)),
      Unpacked::Symbol(NameId::new(1)),
    );
  }
}
