use super::*;

pub(crate) struct Text {
  lines: LineIndex,
  source: String,
}

impl Text {
  pub(crate) fn lines(&self, span: Span) -> impl Iterator<Item = Span> {
    (self.lines.line(span.start)..=self.lines.line(span.end))
      .filter_map(|line| self.lines.span(line))
      .map(move |line| {
        Span::new(line.start.max(span.start), line.end.min(span.end))
      })
      .filter(|line| line.start < line.end)
  }

  pub(crate) fn new(source: String) -> Self {
    Self {
      lines: LineIndex::new(&source),
      source,
    }
  }

  pub(crate) fn offset(&self, position: lsp::Position) -> usize {
    let Some(line) = self.lines.span(position.line.try_into().unwrap()) else {
      return self.source.len();
    };

    let mut units = 0;

    for (i, c) in line.text(&self.source).char_indices() {
      if units >= position.character {
        return line.start + i;
      }

      units += u32::try_from(c.len_utf16()).unwrap();
    }

    line.end
  }

  fn position(&self, offset: usize) -> lsp::Position {
    let line = self.lines.line(offset);

    let start = self.lines.span(line).unwrap().start;

    lsp::Position {
      character: u32::try_from(
        self.source[start..offset].encode_utf16().count(),
      )
      .unwrap(),
      line: u32::try_from(line).unwrap(),
    }
  }

  pub(crate) fn range(&self, span: Span) -> lsp::Range {
    lsp::Range {
      end: self.position(span.end),
      start: self.position(span.start),
    }
  }

  pub(crate) fn source(&self) -> &str {
    &self.source
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn lines() {
    let text = Text::new("foo\r\n\rbar\nbaz".into());

    assert_eq!(
      text
        .lines(Span::new(1, 11))
        .map(|line| line.text(text.source()))
        .collect::<Vec<&str>>(),
      ["oo", "bar", "b"]
    );
  }

  #[test]
  fn positions() {
    #[track_caller]
    fn case(source: &str, (line, character): (u32, u32), expected: usize) {
      let position = lsp::Position { character, line };

      let text = Text::new(source.into());

      assert_eq!(text.offset(position), expected);
      assert_eq!(text.position(expected), position);
    }

    case("foo", (0, 0), 0);
    case("😀foo\r\nbar", (0, 5), 7);
    case("😀foo\r\nbar", (1, 1), 10);
    case("foo\rbar", (1, 1), 5);
  }

  #[test]
  fn positions_are_clamped() {
    #[track_caller]
    fn case(source: &str, (line, character): (u32, u32), expected: usize) {
      assert_eq!(
        Text::new(source.into()).offset(lsp::Position { character, line }),
        expected
      );
    }

    case("foo\r\nbar", (0, 9), 3);
    case("foo\r\nbar", (1, 9), 8);
    case("foo\r\nbar", (2, 0), 8);
  }
}
