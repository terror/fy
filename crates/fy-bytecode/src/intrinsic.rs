#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Intrinsic {
  Cons,
  Empty,
  First,
  Get,
  GetOr,
  Length,
  Nil,
  Not,
  Put,
  Rest,
}

impl Intrinsic {
  pub const ALL: &[Self] = &[
    Self::Cons,
    Self::Empty,
    Self::First,
    Self::Get,
    Self::GetOr,
    Self::Length,
    Self::Nil,
    Self::Not,
    Self::Put,
    Self::Rest,
  ];

  pub fn arity(self) -> usize {
    match self {
      Self::Cons | Self::Get => 2,
      Self::Empty
      | Self::First
      | Self::Length
      | Self::Nil
      | Self::Not
      | Self::Rest => 1,
      Self::GetOr | Self::Put => 3,
    }
  }

  pub fn name(self) -> &'static str {
    match self {
      Self::Cons => "cons",
      Self::Empty => "empty?",
      Self::First => "first",
      Self::Get | Self::GetOr => "get",
      Self::Length => "length",
      Self::Nil => "nil?",
      Self::Not => "not",
      Self::Put => "put",
      Self::Rest => "rest",
    }
  }

  pub fn new(name: &str, arity: usize) -> Option<Self> {
    Self::ALL
      .iter()
      .copied()
      .find(|intrinsic| intrinsic.name() == name && intrinsic.arity() == arity)
  }
}
