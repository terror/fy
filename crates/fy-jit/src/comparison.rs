use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Comparison {
  Equal,
  Greater,
  GreaterOrEqual,
  Less,
  LessOrEqual,
}

impl Comparison {
  pub(crate) fn float(self) -> Option<FloatCC> {
    match self {
      Self::Equal => None,
      Self::Greater => Some(FloatCC::GreaterThan),
      Self::GreaterOrEqual => Some(FloatCC::GreaterThanOrEqual),
      Self::Less => Some(FloatCC::LessThan),
      Self::LessOrEqual => Some(FloatCC::LessThanOrEqual),
    }
  }

  pub(crate) fn integer(self) -> IntCC {
    match self {
      Self::Equal => IntCC::Equal,
      Self::Greater => IntCC::SignedGreaterThan,
      Self::GreaterOrEqual => IntCC::SignedGreaterThanOrEqual,
      Self::Less => IntCC::SignedLessThan,
      Self::LessOrEqual => IntCC::SignedLessThanOrEqual,
    }
  }

  pub(crate) fn new(operator: Operator) -> Option<Self> {
    match operator {
      Operator::Equal => Some(Self::Equal),
      Operator::Greater => Some(Self::Greater),
      Operator::GreaterOrEqual => Some(Self::GreaterOrEqual),
      Operator::Less => Some(Self::Less),
      Operator::LessOrEqual => Some(Self::LessOrEqual),
      Operator::Add
      | Operator::Divide
      | Operator::Multiply
      | Operator::Quotient
      | Operator::Remainder
      | Operator::Subtract => None,
    }
  }
}
