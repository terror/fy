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
    Self::Subtract,
  ];

  pub fn from_name(name: &str) -> Option<Self> {
    Self::ALL
      .iter()
      .copied()
      .find(|operator| operator.name() == name)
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
      Self::Subtract => "-",
    }
  }
}
