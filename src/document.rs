use super::*;

pub(crate) struct Document {
  parse: Parse,
  source: String,
  version: i32,
}

impl Document {
  pub(crate) fn change(
    &mut self,
    change: lsp::TextDocumentContentChangeEvent,
    version: i32,
  ) {
    let lsp::TextDocumentContentChangeEvent { range, text, .. } = change;

    if let Some(range) = range {
      let start = self.offset(range.start);

      let edit = Edit {
        span: Span::new(start, self.offset(range.end).max(start)),
        text,
      };

      self.parse = self.parse.edit(&edit);
      self.source = edit.apply(&self.source);
      self.version = version;
    } else {
      *self = Self::new(text, version);
    }
  }

  pub(crate) fn diagnostics(&self) -> Vec<lsp::Diagnostic> {
    self
      .parse
      .errors
      .iter()
      .map(|error| lsp::Diagnostic {
        message: error.kind.to_string(),
        range: self.range(error.span),
        severity: Some(lsp::DiagnosticSeverity::ERROR),
        source: Some(env!("CARGO_PKG_NAME").into()),
        ..lsp::Diagnostic::default()
      })
      .collect()
  }

  fn elements(node: &SyntaxNode) -> impl Iterator<Item = SyntaxElement> {
    node.children_with_tokens().filter(|element| {
      !element.kind().is_trivia() && element.kind() != SyntaxKind::Opener
    })
  }

  pub(crate) fn folding_ranges(&self) -> Vec<lsp::FoldingRange> {
    self
      .parse
      .root()
      .descendants()
      .filter(|node| {
        node.kind() == SyntaxKind::String
          || Bracket::from_kind(node.kind()).is_some()
      })
      .map(|node| self.range(node.text_range().into()))
      .filter(|range| range.start.line < range.end.line)
      .map(|range| lsp::FoldingRange {
        end_line: range.end.line,
        start_line: range.start.line,
        ..lsp::FoldingRange::default()
      })
      .collect()
  }

  pub(crate) fn formatting(&self) -> Option<Vec<lsp::TextEdit>> {
    let formatted = format("", &self.source).ok()?;

    if formatted == self.source {
      return Some(Vec::new());
    }

    Some(vec![lsp::TextEdit {
      new_text: formatted,
      range: self.range(Span::new(0, self.source.len())),
    }])
  }

  pub(crate) fn new(source: String, version: i32) -> Self {
    Self {
      parse: Parse::new(&source),
      source,
      version,
    }
  }

  fn offset(&self, position: lsp::Position) -> usize {
    let mut start = 0;

    for _ in 0..position.line {
      match self.source[start..].find('\n') {
        Some(newline) => start += newline + 1,
        None => return self.source.len(),
      }
    }

    let mut units = 0;

    for (i, c) in self.source[start..].char_indices() {
      if units >= position.character || c == '\n' {
        return start + i;
      }

      units += u32::try_from(c.len_utf16()).unwrap();
    }

    self.source.len()
  }

  fn position(&self, offset: usize) -> lsp::Position {
    let before = &self.source[..offset];

    let start = before.rfind('\n').map_or(0, |newline| newline + 1);

    lsp::Position {
      character: u32::try_from(before[start..].encode_utf16().count()).unwrap(),
      line: u32::try_from(before.matches('\n').count()).unwrap(),
    }
  }

  fn range(&self, span: Span) -> lsp::Range {
    lsp::Range {
      end: self.position(span.end),
      start: self.position(span.start),
    }
  }

  pub(crate) fn selection_range(
    &self,
    position: lsp::Position,
  ) -> lsp::SelectionRange {
    let offset = u32::try_from(self.offset(position)).unwrap();

    let root = self.parse.root();

    let token = root
      .token_at_offset(offset.into())
      .max_by_key(|token| !token.kind().is_trivia());

    let mut spans = Vec::new();

    if let Some(token) = token {
      spans.push(Span::from(token.text_range()));

      spans.extend(
        token
          .parent_ancestors()
          .map(|node| Span::from(node.text_range())),
      );

      spans.dedup();
    } else {
      spans.push(Span::from(root.text_range()));
    }

    spans
      .into_iter()
      .rev()
      .fold(None, |parent, span| {
        Some(lsp::SelectionRange {
          parent: parent.map(Box::new),
          range: self.range(span),
        })
      })
      .unwrap()
  }

  fn symbol(&self, node: &SyntaxNode) -> Option<lsp::DocumentSymbol> {
    if node.kind() != SyntaxKind::Form {
      return None;
    }

    let mut elements = Self::elements(node);

    let keyword = elements.next()?;

    let target = elements.next()?;

    let (name, called) = if target.kind() == SyntaxKind::Form {
      (Self::elements(target.as_node()?).next()?, true)
    } else {
      (target, false)
    };

    let name = name.into_token()?;

    if name.kind() != SyntaxKind::Symbol {
      return None;
    }

    let kind = match keyword.as_token()?.text() {
      "define" | "define-once" if called => lsp::SymbolKind::FUNCTION,
      "define" | "define-once" => lsp::SymbolKind::VARIABLE,
      "macro" => lsp::SymbolKind::OPERATOR,
      "struct" => lsp::SymbolKind::STRUCT,
      _ => return None,
    };

    #[expect(deprecated)]
    Some(lsp::DocumentSymbol {
      children: None,
      deprecated: None,
      detail: None,
      kind,
      name: name.text().into(),
      range: self.range(node.text_range().into()),
      selection_range: self.range(name.text_range().into()),
      tags: None,
    })
  }

  pub(crate) fn symbols(&self) -> Vec<lsp::DocumentSymbol> {
    self
      .parse
      .root()
      .children()
      .filter_map(|node| self.symbol(&node))
      .collect()
  }

  pub(crate) fn version(&self) -> i32 {
    self.version
  }
}
