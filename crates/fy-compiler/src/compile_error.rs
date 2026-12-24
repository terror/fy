use super::*;

#[derive(Debug, PartialEq)]
pub struct CompileError {
  pub kind: CompileErrorKind,
  pub span: Span,
}
