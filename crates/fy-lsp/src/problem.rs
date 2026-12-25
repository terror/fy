use super::*;

pub(crate) struct Problem {
  pub(crate) kind: ProblemKind,
  pub(crate) message: String,
  pub(crate) span: Span,
}
