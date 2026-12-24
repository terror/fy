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

    let start = before.rfind('\n').map_or(0, |newline| newline + 1);

    (
      before.matches('\n').count() + 1,
      before[start..].chars().count() + 1,
    )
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
