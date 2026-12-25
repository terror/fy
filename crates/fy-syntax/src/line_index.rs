use super::*;

#[derive(Clone, Debug, PartialEq)]
pub struct LineIndex(Vec<Span>);

impl LineIndex {
  #[must_use]
  pub fn line(&self, offset: usize) -> usize {
    self.0.partition_point(|line| line.start <= offset) - 1
  }

  #[must_use]
  pub fn new(source: &str) -> Self {
    let mut lines = Vec::new();

    let mut start = 0;

    for (end, newline) in source.match_indices(['\n', '\r']) {
      let next = end + newline.len();

      if source[end..].starts_with("\r\n") {
        lines.push(Span::new(start, end));
        start = next + 1;
      } else if next > start {
        lines.push(Span::new(start, end));
        start = next;
      }
    }

    lines.push(Span::new(start, source.len()));

    Self(lines)
  }

  #[must_use]
  pub fn span(&self, line: usize) -> Option<Span> {
    self.0.get(line).copied()
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn lines() {
    #[track_caller]
    fn case(source: &str, expected: &[&str]) {
      let index = LineIndex::new(source);

      assert_eq!(
        index
          .0
          .iter()
          .map(|line| line.text(source))
          .collect::<Vec<&str>>(),
        expected
      );

      for (i, line) in index.0.iter().enumerate() {
        assert_eq!(index.line(line.start), i);
        assert_eq!(index.line(line.end), i);
        assert_eq!(index.span(i), Some(*line));
      }
    }

    case("", &[""]);
    case("foo\n", &["foo", ""]);
    case(
      "foo\r\n\r\nbar\rbaz\n\nbob",
      &["foo", "", "bar", "baz", "", "bob"],
    );
    case("foo\n\r\r", &["foo", "", "", ""]);
  }
}
