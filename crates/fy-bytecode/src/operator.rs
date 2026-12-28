#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Operator {
  Add,
  Divide,
  Equal,
  Greater,
  GreaterOrEqual,
  Less,
  LessOrEqual,
  Multiply,
  Quotient,
  Remainder,
  Subtract,
}

impl Operator {
  pub const ALL: &[Self] = &[
    Self::Add,
    Self::Divide,
    Self::Equal,
    Self::Greater,
    Self::GreaterOrEqual,
    Self::Less,
    Self::LessOrEqual,
    Self::Multiply,
    Self::Quotient,
    Self::Remainder,
    Self::Subtract,
  ];

  pub fn from_name(name: &str) -> Option<Self> {
    Self::ALL
      .iter()
      .copied()
      .find(|operator| operator.name() == name)
  }

  pub fn is_comparison(self) -> bool {
    match self {
      Self::Add
      | Self::Divide
      | Self::Multiply
      | Self::Quotient
      | Self::Remainder
      | Self::Subtract => false,
      Self::Equal
      | Self::Greater
      | Self::GreaterOrEqual
      | Self::Less
      | Self::LessOrEqual => true,
    }
  }

  pub fn is_variadic(self) -> bool {
    match self {
      Self::Add | Self::Divide | Self::Multiply | Self::Subtract => true,
      Self::Equal
      | Self::Greater
      | Self::GreaterOrEqual
      | Self::Less
      | Self::LessOrEqual
      | Self::Quotient
      | Self::Remainder => false,
    }
  }

  pub fn name(self) -> &'static str {
    match self {
      Self::Add => "+",
      Self::Divide => "/",
      Self::Equal => "=",
      Self::Greater => ">",
      Self::GreaterOrEqual => ">=",
      Self::Less => "<",
      Self::LessOrEqual => "<=",
      Self::Multiply => "*",
      Self::Quotient => "div",
      Self::Remainder => "mod",
      Self::Subtract => "-",
    }
  }
}
