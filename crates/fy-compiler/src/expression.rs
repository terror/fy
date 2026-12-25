use super::*;

#[derive(Debug)]
pub(crate) struct Expression {
  pub(crate) kind: ExpressionKind,
  pub(crate) span: Span,
}

impl Expression {
  pub(crate) fn nil(span: Span) -> Self {
    Self {
      kind: ExpressionKind::Constant(Literal::Nil),
      span,
    }
  }
}
