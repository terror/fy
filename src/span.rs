use super::*;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Span {
  pub end: usize,
  pub start: usize,
}

impl Span {
  pub(crate) fn new(start: usize, end: usize) -> Self {
    Self { end, start }
  }

  pub(crate) fn text(self, source: &str) -> &str {
    &source[self.start..self.end]
  }
}

impl From<TextRange> for Span {
  fn from(range: TextRange) -> Self {
    Self::new(range.start().into(), range.end().into())
  }
}
