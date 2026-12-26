use super::*;

#[derive(Default)]
pub(crate) struct Lowerer {
  comments: Vec<Span>,
  discards: Vec<Discard>,
}

impl Lowerer {
  fn block(indentation: &str, text: &str, line_start: bool) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");

    text
      .split_inclusive('\n')
      .enumerate()
      .map(|(i, line)| {
        if i == 0 && !line_start {
          line
        } else {
          line
            .strip_prefix(indentation)
            .unwrap_or_else(|| line.trim_start_matches([' ', '\t']))
        }
      })
      .collect::<String>()
  }

  fn data(&mut self, node: &SyntaxNode) -> Vec<Datum> {
    let mut data = Vec::new();

    let mut pending = Vec::new();

    for element in node.children_with_tokens() {
      match element.kind() {
        SyntaxKind::Comment => {
          self.comments.push(element.text_range().into());
        }
        SyntaxKind::DatumComment => {
          self.comments.push(element.text_range().into());

          pending.extend(Self::default().data(element.as_node().unwrap()));
        }
        SyntaxKind::Arrow
        | SyntaxKind::Ampersand
        | SyntaxKind::Closer
        | SyntaxKind::Colon
        | SyntaxKind::DatumCommentMarker
        | SyntaxKind::Dot
        | SyntaxKind::Label
        | SyntaxKind::Opener
        | SyntaxKind::Prefix
        | SyntaxKind::Whitespace => {}
        _ => {
          let datum = self.datum(&element);

          self
            .discards
            .extend(pending.drain(..).map(|discarded| Discard {
              datum: discarded,
              target: Some(datum.span),
            }));

          data.push(datum);
        }
      }
    }

    self
      .discards
      .extend(pending.into_iter().map(|datum| Discard {
        datum,
        target: None,
      }));

    data
  }

  fn datum(&mut self, element: &SyntaxElement) -> Datum {
    let span = Span::from(element.text_range());

    let kind = match element {
      NodeOrToken::Node(node) => self.node(node),
      NodeOrToken::Token(token) => Self::token(token),
    };

    Datum { kind, span }
  }

  fn fields(node: &SyntaxNode) -> Vec<String> {
    node
      .children_with_tokens()
      .skip_while(|element| element.kind() != SyntaxKind::Dot)
      .filter_map(|element| match element {
        NodeOrToken::Token(token) if token.kind() == SyntaxKind::Symbol => {
          Some(token.text().into())
        }
        _ => None,
      })
      .collect()
  }

  fn key(&mut self, label: &SyntaxNode) -> Key {
    match self.datum(&label.first_child_or_token().unwrap()).kind {
      DatumKind::Integer(integer) => Key::Integer(integer),
      DatumKind::String(segments) => Key::String(
        segments
          .into_iter()
          .map(|segment| match segment {
            Segment::Hole(_) => unreachable!("label strings have no holes"),
            Segment::Text(text) => text,
          })
          .collect(),
      ),
      DatumKind::Symbol(name) => Key::Symbol(name),
      kind => unreachable!("invalid label {kind:?}"),
    }
  }

  pub(crate) fn lower(root: &SyntaxNode) -> Module {
    let mut lowerer = Self::default();

    let data = lowerer.data(root);

    let Self {
      mut comments,
      discards,
    } = lowerer;

    comments.sort_by_key(|span| span.start);

    Module {
      comments,
      data,
      discards,
    }
  }

  fn node(&mut self, node: &SyntaxNode) -> DatumKind {
    match node.kind() {
      SyntaxKind::Accessor => {
        DatumKind::Accessor(Self::fields(node).pop().unwrap())
      }
      SyntaxKind::Arm => {
        let [pattern, result] =
          <[Datum; 2]>::try_from(self.data(node)).unwrap();

        DatumKind::Arm {
          pattern: pattern.into(),
          result: result.into(),
        }
      }
      SyntaxKind::Form => DatumKind::Form(self.data(node)),
      SyntaxKind::List => DatumKind::List(self.data(node)),
      SyntaxKind::Map => DatumKind::Map(self.data(node)),
      SyntaxKind::Pair => {
        let label = node.first_child().unwrap();

        DatumKind::Pair {
          key: self.key(&label),
          label: label.text_range().into(),
          value: self.data(node).pop().map(Box::new),
        }
      }
      SyntaxKind::Path => DatumKind::Path {
        fields: Self::fields(node),
        object: self.datum(&node.first_child_or_token().unwrap()).into(),
      },
      SyntaxKind::Prefixed => {
        let token = node.first_token().unwrap();

        DatumKind::Prefixed {
          datum: self.data(node).pop().unwrap().into(),
          prefix: *Prefix::ALL
            .iter()
            .find(|prefix| prefix.text() == token.text())
            .unwrap(),
        }
      }
      SyntaxKind::Spread => {
        DatumKind::Spread(self.data(node).pop().unwrap().into())
      }
      SyntaxKind::String => DatumKind::String(self.string(node)),
      kind => unreachable!("{kind:?} is not a datum"),
    }
  }

  fn string(&mut self, node: &SyntaxNode) -> Vec<Segment> {
    let elements = node.children_with_tokens().collect::<Vec<_>>();

    let block = elements
      .first()
      .and_then(NodeOrToken::as_token)
      .is_some_and(|token| token.text().starts_with("\"\"\""));

    let indentation = match elements.iter().rev().nth(1) {
      Some(NodeOrToken::Token(token))
        if block && token.kind() == SyntaxKind::StringText =>
      {
        token
          .text()
          .rsplit(['\n', '\r'])
          .next()
          .unwrap_or_default()
          .to_string()
      }
      _ => String::new(),
    };

    let mut segments = Vec::new();

    let mut text = String::new();

    let mut line_start = true;

    for element in &elements {
      match element {
        NodeOrToken::Node(hole) => {
          segments.push(Segment::Text(mem::take(&mut text)));
          segments.push(Segment::Hole(self.data(hole).pop().unwrap()));
          line_start = false;
        }
        NodeOrToken::Token(token) => match token.kind() {
          SyntaxKind::Escape => {
            text.push(functions::unescape(token.text()).unwrap().0);
            line_start = false;
          }
          SyntaxKind::RawString => {
            let raw = token.text().trim_start_matches('r');

            let hashes = raw.len() - raw.trim_start_matches('#').len();

            text.push_str(&raw[hashes + 1..raw.len() - hashes - 1]);
          }
          SyntaxKind::StringText if block => {
            text.push_str(&Self::block(&indentation, token.text(), line_start));
          }
          SyntaxKind::StringText => text.push_str(token.text()),
          _ => {}
        },
      }
    }

    if block && text.ends_with('\n') {
      text.pop();
    }

    segments.push(Segment::Text(text));

    segments.retain(|segment| *segment != Segment::Text(String::new()));

    segments
  }

  fn token(token: &SyntaxToken) -> DatumKind {
    match token.kind() {
      SyntaxKind::Boolean => DatumKind::Boolean(token.text() == "true"),
      SyntaxKind::Ellipsis => DatumKind::Ellipsis,
      SyntaxKind::Float | SyntaxKind::Integer => {
        match token.text().parse::<Number>().unwrap() {
          Number::Float(value) => DatumKind::Float(value),
          Number::Integer(value) => DatumKind::Integer(value),
        }
      }
      SyntaxKind::Nil => DatumKind::Nil,
      SyntaxKind::Symbol => DatumKind::Symbol(token.text().into()),
      kind => unreachable!("{kind:?} is not a datum"),
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn discards() {
    #[track_caller]
    fn case(source: &str, expected: &[(&str, Option<&str>)]) {
      let module = parse("foo", source).unwrap();

      assert_eq!(
        module
          .discards
          .iter()
          .map(|discard| {
            (
              discard.datum.to_string(),
              discard.target.map(|span| span.text(source)),
            )
          })
          .collect::<Vec<_>>(),
        expected
          .iter()
          .map(|(datum, target)| ((*datum).to_string(), *target))
          .collect::<Vec<_>>()
      );
    }

    case("#;a b", &[("a", Some("b"))]);
    case("(x #;a b)", &[("a", Some("b"))]);
    case("#;a #;b c", &[("a", Some("c")), ("b", Some("c"))]);
    case("#;a", &[("a", None)]);
    case("#;a ; foo\nb", &[("a", Some("b"))]);
    case("#;(a #;b c) d", &[("(a c)", Some("d"))]);
    case("#; #; a b c", &[("b", Some("c"))]);
  }
}
