use super::*;

#[derive(Clone, Debug, PartialEq)]
pub struct SyntaxError {
  pub kind: SyntaxErrorKind,
  pub span: Span,
}

impl SyntaxError {
  pub(crate) fn is_open_ended(&self) -> bool {
    self.kind == SyntaxErrorKind::UnclosedString
      && self.span.end - self.span.start > 1
  }

  pub fn sort(mut errors: Vec<Self>) -> Vec<Self> {
    errors.sort_by_cached_key(|error| {
      (error.span.start, error.span.end, error.kind.to_string())
    });

    errors
  }
}
