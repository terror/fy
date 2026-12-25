use super::*;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
pub struct Span {
  pub end: usize,
  pub start: usize,
}

impl Span {
  pub fn new(start: usize, end: usize) -> Self {
    Self { end, start }
  }

  pub fn position(self, source: &str) -> (usize, usize) {
    let before = &source[..self.start];

    let lines = LineIndex::new(before);

    let line = lines.line(self.start);

    let start = lines.span(line).unwrap().start;

    (line + 1, before[start..].chars().count() + 1)
  }

  pub fn text(self, source: &str) -> &str {
    &source[self.start..self.end]
  }
}

impl From<TextRange> for Span {
  fn from(range: TextRange) -> Self {
    Self::new(range.start().into(), range.end().into())
  }
}
