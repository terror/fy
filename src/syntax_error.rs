use super::*;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SyntaxError {
  pub(crate) kind: SyntaxErrorKind,
  pub(crate) span: Span,
}

impl SyntaxError {
  pub(crate) fn sort(mut errors: Vec<Self>) -> Vec<Self> {
    errors.sort_by_cached_key(|error| {
      (error.span.start, error.span.end, error.kind.to_string())
    });

    errors
  }
}
