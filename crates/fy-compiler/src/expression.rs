use super::*;

#[derive(Debug)]
pub(crate) struct Expression {
  pub(crate) kind: ExpressionKind,
  pub(crate) span: Span,
}
