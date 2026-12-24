use super::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Occurrence {
  pub referent: Referent,
  pub shorthand: bool,
  pub span: Span,
}
