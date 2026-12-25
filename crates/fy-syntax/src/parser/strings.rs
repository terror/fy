use super::*;

impl Parser<'_> {
  fn block(&mut self) -> Child {
    let start = self.position;

    let newline = ["\r\n", "\n", "\r"]
      .into_iter()
      .find(|newline| self.rest()[3..].starts_with(newline));

    if newline.is_none() {
      self.error(SyntaxErrorKind::BlockLayout, Span::new(start, start + 3));
    }

    let mut children = vec![self.token(
      SyntaxKind::StringOpen,
      Tag::Datum,
      3 + newline.map_or(0, str::len),
    )];

    let mut lines = vec![self.position];

    loop {
      let text = self
        .rest()
        .find("\"\"\"")
        .into_iter()
        .chain(self.rest().find(['{', '\\']))
        .min()
        .unwrap_or(self.rest().len());

      if text > 0 {
        let base = self.position;

        lines.extend(
          self.rest()[..text]
            .match_indices(['\n', '\r'])
            .filter(|(i, _)| !self.rest()[*i..].starts_with("\r\n"))
            .map(|(i, _)| base + i + 1),
        );

        children.push(self.token(SyntaxKind::StringText, Tag::Datum, text));
      }

      match self.peek() {
        None => {
          self.error(
            SyntaxErrorKind::UnclosedString,
            Span::new(start, start + 3),
          );

          break;
        }
        Some('{') => children.push(self.hole()),
        Some('\\') => children.push(self.escape()),
        Some(_) => {
          self.block_layout(&lines);

          children.push(self.token(SyntaxKind::StringClose, Tag::Datum, 3));

          break;
        }
      }
    }

    Child::node(SyntaxKind::String, Tag::Datum, children)
  }

  fn block_layout(&mut self, lines: &[usize]) {
    let blank = |text: &str| text.chars().all(|c| matches!(c, ' ' | '\t'));

    let close = self.position;

    let indentation = &self.source[*lines.last().unwrap()..close];

    if !blank(indentation) {
      self.error(SyntaxErrorKind::BlockLayout, Span::new(close, close + 3));
      return;
    }

    for line in lines {
      let rest = &self.source[*line..close];

      let text = &rest[..rest.find(['\n', '\r']).unwrap_or(rest.len())];

      if !text.starts_with(indentation) && !blank(text) {
        self.error(
          SyntaxErrorKind::BlockIndentation,
          Span::new(*line, line + text.len()),
        );
      }
    }
  }

  fn escape(&mut self) -> Child {
    let start = self.position;

    let length = if let Some((_, length)) = functions::unescape(self.rest()) {
      length
    } else {
      let character = self.rest()[1..].chars().next();

      let length = match self.rest().strip_prefix("\\u{") {
        Some(rest) if let Some(end) = rest.find('}') => end + 4,
        _ => 1 + character.map_or(0, char::len_utf8),
      };

      if let Some(character) = character {
        self.error(
          SyntaxErrorKind::InvalidEscape { character },
          Span::new(start, start + length),
        );
      }

      length
    };

    self.token(SyntaxKind::Escape, Tag::Datum, length)
  }

  fn hole(&mut self) -> Child {
    let start = self.position;

    if self.stack.len() >= Self::MAX_DEPTH {
      return self.abort();
    }

    let opener = self.token(SyntaxKind::Opener, Tag::Datum, 1);

    self.stack.push(Some(Bracket::Curly));

    let (mut children, closed) = self.children(Some(Bracket::Curly));

    self.stack.pop();

    if closed {
      self.report_unclosed();
    } else {
      self.unclosed = None;

      self.error(
        SyntaxErrorKind::Unclosed { character: '{' },
        Span::new(start, start + 1),
      );
    }

    let mut data = children.iter().filter(|child| child.tag != Tag::Trivia);

    let (first, second) = (data.next(), data.next());

    if let Some(child) = first {
      self.misplaced(child);
    }

    let end = self.position + usize::from(closed);

    if closed && first.is_none() {
      self.error(SyntaxErrorKind::EmptyHole, Span::new(start, end));
    }

    if let Some(second) = second {
      self.error(SyntaxErrorKind::CrowdedHole, second.span);
    } else if closed
      && first.is_some_and(|child| {
        matches!(
          child.kind(),
          SyntaxKind::Boolean
            | SyntaxKind::Float
            | SyntaxKind::Integer
            | SyntaxKind::Nil
            | SyntaxKind::String
        )
      })
    {
      self.error(SyntaxErrorKind::LiteralHole, Span::new(start, end));
    }

    children.insert(0, opener);

    if closed {
      children.push(self.token(SyntaxKind::Closer, Tag::Datum, 1));
    }

    Child::node(SyntaxKind::Hole, Tag::Datum, children)
  }

  fn plain(&mut self) -> Child {
    let start = self.position;

    let limit = self.limit;

    self.limit =
      start + self.rest().find(['\n', '\r']).unwrap_or(limit - start);

    let mut children = vec![self.token(SyntaxKind::StringOpen, Tag::Datum, 1)];

    let mut closed = false;

    loop {
      let text = self
        .rest()
        .find(['"', '\\', '{'])
        .unwrap_or(self.rest().len());

      if text > 0 {
        children.push(self.token(SyntaxKind::StringText, Tag::Datum, text));
      }

      match self.peek() {
        None => break,
        Some('\\') => children.push(self.escape()),
        Some('{') => children.push(self.hole()),
        Some(_) => {
          children.push(self.token(SyntaxKind::StringClose, Tag::Datum, 1));
          closed = true;
          break;
        }
      }
    }

    if !closed {
      self.error(SyntaxErrorKind::UnclosedString, Span::new(start, start + 1));
    }

    self.limit = limit;

    Child::node(SyntaxKind::String, Tag::Datum, children)
  }

  fn raw(&mut self) -> Child {
    let start = self.position;

    let (open, close) = if self.rest().starts_with("r#") {
      ("r#\"", "\"#")
    } else {
      ("r\"", "\"")
    };

    let length = if let Some(length) = self.rest()[open.len()..].find(close) {
      open.len() + length + close.len()
    } else {
      self.error(
        SyntaxErrorKind::UnclosedString,
        Span::new(start, start + open.len()),
      );

      self.rest().find(['\n', '\r']).unwrap_or(self.rest().len())
    };

    let token = self.token(SyntaxKind::RawString, Tag::Datum, length);

    Child::node(SyntaxKind::String, Tag::Datum, vec![token])
  }

  pub(super) fn string(&mut self) -> Child {
    let string = if self.rest().starts_with("\"\"\"") {
      self.block()
    } else if self.rest().starts_with('r') {
      self.raw()
    } else {
      self.plain()
    };

    if self.peek() != Some(':') {
      self.boundary();

      return string;
    }

    let holes = match &string.element {
      NodeOrToken::Node(node) => node
        .children()
        .any(|child| child.kind() == SyntaxKind::Hole.into()),
      NodeOrToken::Token(_) => unreachable!("strings are nodes"),
    };

    let colon = self.token(SyntaxKind::Colon, Tag::Datum, 1);

    let label = Child::node(SyntaxKind::Label, Tag::Label, vec![string, colon]);

    if holes {
      self.error(SyntaxErrorKind::LabelHole, label.span);
    }

    self.boundary();

    label
  }
}
