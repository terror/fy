use super::*;

impl<'a> Parser<'a> {
  pub(super) fn classify(&mut self, word: &str, start: usize) -> Child {
    let token = |kind, tag| Self::leaf(kind, tag, word, start);

    match word {
      "&" => return token(SyntaxKind::Ampersand, Tag::Ampersand),
      "+inf" | "+nan" | "-inf" => {
        return token(SyntaxKind::Float, Tag::Datum);
      }
      "." | ":" => return token(SyntaxKind::Symbol, Tag::Datum),
      "..." => return token(SyntaxKind::Ellipsis, Tag::Ellipsis),
      "=>" => return token(SyntaxKind::Arrow, Tag::Arrow),
      "false" | "true" => return token(SyntaxKind::Boolean, Tag::Datum),
      "nil" => return token(SyntaxKind::Nil, Tag::Datum),
      _ => {}
    }

    if let Some(name) = word.strip_suffix(':') {
      return self.label(name, start);
    }

    if Number::is_number(word) {
      return match word.parse::<Number>() {
        Ok(Number::Float(_)) => token(SyntaxKind::Float, Tag::Datum),
        Ok(Number::Integer(_)) => token(SyntaxKind::Integer, Tag::Datum),
        Err(kind) => {
          self.error(kind, Span::new(start, start + word.len()));
          token(SyntaxKind::Error, Tag::Error)
        }
      };
    }

    match word.find('.') {
      None => self.name(word, start),
      Some(0) if !word[1..].contains('.') => {
        Child::node(SyntaxKind::Accessor, Tag::Datum, self.fields(word, start))
      }
      Some(0) => {
        self.error(
          SyntaxErrorKind::InvalidWord { text: word.into() },
          Span::new(start, start + word.len()),
        );

        token(SyntaxKind::Error, Tag::Error)
      }
      Some(dot) => {
        let mut children = vec![self.name(&word[..dot], start)];

        children.extend(self.fields(&word[dot..], start + dot));

        Child::node(SyntaxKind::Path, Tag::Datum, children)
      }
    }
  }

  pub(super) fn fields(&mut self, word: &str, start: usize) -> Vec<Child> {
    let mut children = Vec::new();

    let mut position = start;

    for field in word[1..].split('.') {
      children.push(Self::leaf(SyntaxKind::Dot, Tag::Datum, ".", position));

      if field.is_empty() {
        self.error(
          SyntaxErrorKind::MissingField,
          Span::new(position, position + 1),
        );
      } else {
        children.push(self.name(field, position + 1));
      }

      position += 1 + field.len();
    }

    children
  }

  fn label(&mut self, name: &str, start: usize) -> Child {
    let key = if Number::is_number(name) {
      match name.parse::<Number>() {
        Ok(Number::Integer(_)) => {
          Self::leaf(SyntaxKind::Integer, Tag::Datum, name, start)
        }
        _ => self.name(name, start),
      }
    } else {
      self.name(name, start)
    };

    let colon =
      Self::leaf(SyntaxKind::Colon, Tag::Datum, ":", start + name.len());

    Child::node(SyntaxKind::Label, Tag::Label, vec![key, colon])
  }

  fn name(&mut self, name: &str, start: usize) -> Child {
    let valid = !name.is_empty()
      && name.chars().all(CharExt::is_symbol_character)
      && !Number::is_number(name)
      && !matches!(name, "=>" | "false" | "nil" | "true");

    if valid {
      return Self::leaf(SyntaxKind::Symbol, Tag::Datum, name, start);
    }

    self.error(
      SyntaxErrorKind::InvalidWord { text: name.into() },
      Span::new(start, start + name.len().max(1)),
    );

    Self::leaf(SyntaxKind::Error, Tag::Error, name, start)
  }

  pub(super) fn word(&mut self) -> &'a str {
    let rest = self.rest();

    let word = &rest[..rest.find(CharExt::is_delimiter).unwrap_or(rest.len())];

    self.position += word.len();

    word
  }
}
