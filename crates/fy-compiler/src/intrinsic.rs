#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Intrinsic {
  Cons,
  Empty,
  First,
  Get,
  Length,
  Nil,
  Not,
  Rest,
}

impl Intrinsic {
  pub const ALL: &[Self] = &[
    Self::Cons,
    Self::Empty,
    Self::First,
    Self::Get,
    Self::Length,
    Self::Nil,
    Self::Not,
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
    }
  }

  pub fn from_name(name: &str) -> Option<Self> {
    Self::ALL
      .iter()
      .copied()
      .find(|intrinsic| intrinsic.name() == name)
  }

  pub fn name(self) -> &'static str {
    match self {
      Self::Cons => "cons",
      Self::Empty => "empty?",
      Self::First => "first",
      Self::Get => "get",
      Self::Length => "length",
      Self::Nil => "nil?",
      Self::Not => "not",
      Self::Rest => "rest",
    }
  }
}
