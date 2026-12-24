use super::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Parse {
  pub errors: Vec<SyntaxError>,
  pub green: GreenNode,
  pub recovered: bool,
}

impl Parse {
  #[must_use]
  pub fn edit(&self, edit: &Edit) -> Self {
    self
      .reparse(edit)
      .unwrap_or_else(|| Self::new(&edit.apply(&self.green.to_string())))
  }

  pub fn module(&self) -> Option<Module> {
    self.errors.is_empty().then(|| Lowerer::lower(&self.root()))
  }

  pub fn new(source: &str) -> Self {
    let parse = Parser::new(source, false, Vec::new()).parse();

    if parse.recovered {
      Parser::new(source, true, Vec::new()).parse()
    } else {
      parse
    }
  }

  fn reparse(&self, edit: &Edit) -> Option<Self> {
    if self.recovered || self.errors.iter().any(SyntaxError::is_open_ended) {
      return None;
    }

    let range = TextRange::new(
      u32::try_from(edit.span.start).ok()?.into(),
      u32::try_from(edit.span.end).ok()?.into(),
    );

    let node = match self.root().covering_element(range) {
      NodeOrToken::Node(node) => node,
      NodeOrToken::Token(token) => token.parent()?,
    };

    node
      .ancestors()
      .find_map(|node| self.reparse_node(&node, edit))
  }

  fn reparse_node(&self, node: &SyntaxNode, edit: &Edit) -> Option<Self> {
    let bracket = Bracket::from_kind(node.kind())?;

    let span = Span::from(node.text_range());

    if edit.span.start <= span.start
      || edit.span.end >= span.end
      || node.last_child_or_token()?.kind() != SyntaxKind::Closer
    {
      return None;
    }

    let mut stack = Vec::new();

    for ancestor in node.ancestors().skip(1) {
      match ancestor.kind() {
        SyntaxKind::DatumComment | SyntaxKind::Prefixed => stack.push(None),
        SyntaxKind::String => return None,
        kind => stack.extend(Bracket::from_kind(kind).map(Some)),
      }
    }

    stack.reverse();

    let text = Edit {
      span: Span::new(edit.span.start - span.start, edit.span.end - span.start),
      text: edit.text.clone(),
    }
    .apply(&node.text().to_string());

    let (green, errors) =
      Parser::new(&text, false, stack).parse_brackets(bracket)?;

    let end = span.start + text.len();

    let errors = self
      .errors
      .iter()
      .filter(|error| {
        error.span == span
          || error.span.start == span.start
            && matches!(error.kind, SyntaxErrorKind::Adjacent { .. })
          || error.span.start < span.start
          || error.span.end > span.end
      })
      .cloned()
      .map(|error| {
        let shift = |offset| {
          if offset >= span.end {
            offset - span.end + end
          } else {
            offset
          }
        };

        SyntaxError {
          span: Span::new(shift(error.span.start), shift(error.span.end)),
          ..error
        }
      })
      .chain(errors.into_iter().map(|error| SyntaxError {
        span: Span::new(
          error.span.start + span.start,
          error.span.end + span.start,
        ),
        ..error
      }))
      .collect::<Vec<SyntaxError>>();

    Some(Self {
      errors: SyntaxError::sort(errors),
      green: node.replace_with(green),
      recovered: false,
    })
  }

  pub fn root(&self) -> SyntaxNode {
    SyntaxNode::new_root(self.green.clone())
  }
}

#[cfg(test)]
mod tests {
  use {super::*, std::ptr};

  #[test]
  fn edits_match_full_parses() {
    let sources = [
      "(a [b {c: 1 & d}] => 'e) (f)",
      "(a \"b{(c d)}e\" ; f\n (g).h i.j)",
      "(a #;(b c) \"\"\"\n  d\n  \"\"\")\n(e)",
      "{(a) b: (c)} [(d e) (f g)]",
      "(a [b )] c) r\"d\"",
      "(a\n(b)\n(c",
      "(a [b] c)",
      "(a) r#\"b\" r\"c d",
    ];

    let insertions = [
      "", "(", ")", "[", "]", "{", "}", "\"", "\"\"\"", ";", "#;", "'", ",@",
      ":", ".", "&", "=>", "...", " ", "\n", "x", "1", "\\", "(x)", "\n(",
      "r\"", "r#\"", "\"#",
    ];

    for source in sources {
      let parse = Parse::new(source);

      for start in 0..=source.len() {
        for end in start..=source.len().min(start + 2) {
          for text in insertions {
            let edit = Edit {
              span: Span::new(start, end),
              text: text.into(),
            };

            let expected = Parse::new(&edit.apply(source));

            assert_eq!(
              expected.green.to_string(),
              edit.apply(source),
              "{source:?} {edit:?}"
            );

            assert_eq!(parse.edit(&edit), expected, "{source:?} {edit:?}");
          }
        }
      }
    }
  }

  #[test]
  fn edits_reuse_unchanged_nodes() {
    let source = "(a (b)) (c (d) (e))";

    let parse = Parse::new(source);

    let edit = Edit {
      span: Span::new(17, 17),
      text: "f".into(),
    };

    let edited = parse.reparse(&edit).unwrap();

    let children = |parse: &Parse| {
      parse
        .green
        .children()
        .filter_map(|child| match child {
          NodeOrToken::Node(node) => Some(ptr::from_ref(node)),
          NodeOrToken::Token(_) => None,
        })
        .collect::<Vec<_>>()
    };

    assert_eq!(children(&parse)[0], children(&edited)[0]);
    assert_ne!(children(&parse)[1], children(&edited)[1]);
  }

  #[test]
  fn missing_closers_do_not_hide_later_forms() {
    let parse = Parse::new("(a (b c)\n(d e)\n(f)");

    assert_eq!(parse.root().children().count(), 3);

    assert_eq!(
      parse.errors,
      [SyntaxError {
        kind: SyntaxErrorKind::Unclosed { character: '(' },
        span: Span::new(0, 1),
      }]
    );
  }
}
