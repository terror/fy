use super::*;

pub(crate) struct Document {
  parse: Parse,
  program: Option<Program>,
  text: Text,
  version: i32,
}

impl Document {
  const TOKENS: &[lsp::SemanticTokenType] = &[
    lsp::SemanticTokenType::COMMENT,
    lsp::SemanticTokenType::FUNCTION,
    lsp::SemanticTokenType::KEYWORD,
    lsp::SemanticTokenType::MACRO,
    lsp::SemanticTokenType::NAMESPACE,
    lsp::SemanticTokenType::NUMBER,
    lsp::SemanticTokenType::PARAMETER,
    lsp::SemanticTokenType::PROPERTY,
    lsp::SemanticTokenType::STRING,
    lsp::SemanticTokenType::STRUCT,
    lsp::SemanticTokenType::VARIABLE,
  ];

  fn active_parameter(
    arguments: &[SyntaxElement],
    parameters: &[SyntaxElement],
    offset: usize,
  ) -> usize {
    let last = parameters.len().saturating_sub(1);

    let current = arguments.last().filter(|argument| {
      offset <= usize::from(argument.text_range().end())
        || Self::label(argument).is_some_and(|(_, value)| !value)
    });

    if let Some((label, _)) = current.and_then(Self::label) {
      return parameters
        .iter()
        .position(|parameter| {
          Self::label(parameter).is_some_and(|(other, _)| other == label)
        })
        .unwrap_or(last);
    }

    let before = arguments
      .iter()
      .filter(|argument| Self::label(argument).is_none())
      .count()
      - usize::from(current.is_some());

    parameters
      .iter()
      .enumerate()
      .filter(|(_, parameter)| Self::label(parameter).is_none())
      .nth(before)
      .map_or(last, |(i, _)| i)
  }

  pub(crate) fn analyze(
    &self,
    path: Option<&Path>,
    workspace: &Workspace,
  ) -> Option<Program> {
    Some(Program::new(
      &self.parse.module()?,
      self.source().into(),
      path,
      workspace,
    ))
  }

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
      self.text = Text::new(edit.apply(self.source()));
      self.version = version;
    } else {
      self.parse = Parse::new(&text);
      self.text = Text::new(text);
      self.version = version;
    }
  }

  pub(crate) fn code_actions(
    &self,
    params: lsp::CodeActionParams,
    levels: &Levels,
    path: Option<&Path>,
    workspace: &Workspace,
  ) -> Vec<lsp::CodeActionOrCommand> {
    let is_wanted = params.context.only.as_ref().is_none_or(|only| {
      only.iter().any(|kind| {
        let kind = kind.as_str();

        kind.is_empty() || kind == "quickfix"
      })
    });

    if !is_wanted {
      return Vec::new();
    }

    let (Some(module), Some(program)) = (self.parse.module(), self.current())
    else {
      return Vec::new();
    };

    let start = self.offset(params.range.start);
    let end = self.offset(params.range.end);

    let mut actions = Vec::new();

    for problem in program.problems() {
      if !matches!(problem.kind, ProblemKind::Lint { .. })
        || problem.span.start > end
        || start > problem.span.end
      {
        continue;
      }

      let Some(diagnostic) = self.problem_diagnostic(problem, levels) else {
        continue;
      };

      for fix in
        QuickFix::new(problem, &module, program, self.source(), path, workspace)
      {
        let edits = fix
          .edits
          .into_iter()
          .map(|edit| lsp::TextEdit {
            new_text: edit.text,
            range: self.range(edit.span),
          })
          .collect::<Vec<lsp::TextEdit>>();

        actions.push(lsp::CodeActionOrCommand::CodeAction(lsp::CodeAction {
          diagnostics: Some(vec![diagnostic.clone()]),
          edit: Some(lsp::WorkspaceEdit {
            changes: Some(
              iter::once((params.text_document.uri.clone(), edits)).collect(),
            ),
            ..lsp::WorkspaceEdit::default()
          }),
          is_preferred: Some(fix.preferred),
          kind: Some(lsp::CodeActionKind::QUICKFIX),
          title: fix.title,
          ..lsp::CodeAction::default()
        }));
      }
    }

    actions
  }

  pub(crate) fn completions(
    &self,
    position: lsp::Position,
  ) -> Vec<lsp::CompletionItem> {
    let offset = self.offset(position);

    let is_text = self
      .token(offset, |kind| kind == SyntaxKind::Whitespace)
      .is_some_and(|token| {
        matches!(
          token.kind(),
          SyntaxKind::Comment
            | SyntaxKind::Escape
            | SyntaxKind::RawString
            | SyntaxKind::StringText
        ) && usize::from(token.text_range().start()) < offset
      });

    if is_text {
      return Vec::new();
    }

    self
      .program
      .as_ref()
      .map_or_default(|program| program.completions(self.source(), offset))
  }

  pub(crate) fn current(&self) -> Option<&Program> {
    self
      .program
      .as_ref()
      .filter(|_| self.parse.errors.is_empty())
  }

  fn diagnostic(
    &self,
    span: Span,
    message: String,
    severity: lsp::DiagnosticSeverity,
    code: Option<lsp::NumberOrString>,
    tags: Option<Vec<lsp::DiagnosticTag>>,
  ) -> lsp::Diagnostic {
    lsp::Diagnostic {
      code,
      message,
      range: self.range(span),
      severity: Some(severity),
      source: Some("fy".into()),
      tags,
      ..lsp::Diagnostic::default()
    }
  }

  pub(crate) fn diagnostics(&self, levels: &Levels) -> Vec<lsp::Diagnostic> {
    self
      .parse
      .errors
      .iter()
      .map(|error| {
        self.diagnostic(
          error.span,
          error.kind.to_string(),
          lsp::DiagnosticSeverity::ERROR,
          None,
          None,
        )
      })
      .chain(
        self
          .current()
          .into_iter()
          .flat_map(Program::problems)
          .filter_map(|problem| self.problem_diagnostic(problem, levels)),
      )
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
    let formatted = format("", self.source()).ok()?;

    if formatted == self.source() {
      return Some(Vec::new());
    }

    Some(vec![lsp::TextEdit {
      new_text: formatted,
      range: self.range(Span::new(0, self.source().len())),
    }])
  }

  pub(crate) fn hover(&self, position: lsp::Position) -> Option<lsp::Hover> {
    let offset = self.offset(position);

    let program = self.current()?;

    let (value, span) = program.hover(offset).or_else(|| {
      let token = self.token(offset, SyntaxKind::is_trivia)?;

      let usage = fy_compiler::usage(token.text())?;

      Self::is_head(&token).then(|| {
        (
          functions::markdown(&functions::usage(usage), ""),
          token.text_range().into(),
        )
      })
    })?;

    Some(lsp::Hover {
      contents: lsp::HoverContents::Markup(lsp::MarkupContent {
        kind: lsp::MarkupKind::Markdown,
        value,
      }),
      range: Some(self.range(span)),
    })
  }

  fn is_head(token: &SyntaxToken) -> bool {
    token.parent().is_some_and(|parent| {
      parent.kind() == SyntaxKind::Form
        && Self::elements(&parent)
          .next()
          .is_some_and(|element| element.text_range() == token.text_range())
    })
  }

  fn label(element: &SyntaxElement) -> Option<(String, bool)> {
    let pair = element.as_node()?;

    let label = pair
      .first_child()
      .filter(|label| label.kind() == SyntaxKind::Label)?;

    Some((label.to_string(), Self::elements(pair).nth(1).is_some()))
  }

  pub(crate) fn legend() -> lsp::SemanticTokensLegend {
    lsp::SemanticTokensLegend {
      token_modifiers: Vec::new(),
      token_types: Self::TOKENS.to_vec(),
    }
  }

  pub(crate) fn new(source: String, version: i32) -> Self {
    Self {
      parse: Parse::new(&source),
      program: None,
      text: Text::new(source),
      version,
    }
  }

  pub(crate) fn offset(&self, position: lsp::Position) -> usize {
    self.text.offset(position)
  }

  fn problem_diagnostic(
    &self,
    problem: &Problem,
    levels: &Levels,
  ) -> Option<lsp::Diagnostic> {
    let (code, severity, tags) = match &problem.kind {
      ProblemKind::Error => (None, lsp::DiagnosticSeverity::ERROR, None),
      ProblemKind::Lint { name, unnecessary } => {
        let severity = match levels.get(name) {
          Level::Error => lsp::DiagnosticSeverity::ERROR,
          Level::Off => return None,
          Level::Warning => lsp::DiagnosticSeverity::WARNING,
        };

        (
          Some(lsp::NumberOrString::String((*name).into())),
          severity,
          unnecessary.then(|| vec![lsp::DiagnosticTag::UNNECESSARY]),
        )
      }
      ProblemKind::Undefined => (None, lsp::DiagnosticSeverity::WARNING, None),
    };

    Some(self.diagnostic(
      problem.span,
      problem.message.clone(),
      severity,
      code,
      tags,
    ))
  }

  pub(crate) fn range(&self, span: Span) -> lsp::Range {
    self.text.range(span)
  }

  pub(crate) fn rename(
    &self,
    position: lsp::Position,
    name: &str,
    path: Option<&Path>,
    workspace: &Workspace,
  ) -> Result<Vec<lsp::TextEdit>, String> {
    Ok(
      self
        .current()
        .ok_or("fix the errors in this file first")?
        .rename(self.offset(position), name, path, workspace)?
        .into_iter()
        .map(|edit| lsp::TextEdit {
          new_text: edit.text,
          range: self.range(edit.span),
        })
        .collect(),
    )
  }

  pub(crate) fn renameable(
    &self,
    position: lsp::Position,
  ) -> Result<lsp::Range, String> {
    let (_, span) = self
      .current()
      .ok_or("fix the errors in this file first")?
      .renameable(self.offset(position))?;

    Ok(self.range(span))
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

  pub(crate) fn semantic_tokens(&self) -> Vec<lsp::SemanticToken> {
    let mut tokens = Vec::new();

    let mut last = lsp::Position::default();

    for token in self
      .parse
      .root()
      .descendants_with_tokens()
      .filter_map(SyntaxElement::into_token)
    {
      let Some(kind) = self.token_type(&token) else {
        continue;
      };

      let index = Self::TOKENS
        .iter()
        .position(|other| *other == kind)
        .unwrap();

      for span in self.text.lines(token.text_range().into()) {
        let lsp::Range { start, end } = self.range(span);

        tokens.push(lsp::SemanticToken {
          delta_line: start.line - last.line,
          delta_start: if start.line == last.line {
            start.character - last.character
          } else {
            start.character
          },
          length: end.character - start.character,
          token_modifiers_bitset: 0,
          token_type: u32::try_from(index).unwrap(),
        });

        last = start;
      }
    }

    tokens
  }

  pub(crate) fn set_program(&mut self, program: Option<Program>) {
    if program.is_some() {
      self.program = program;
    }
  }

  pub(crate) fn signature_help(
    &self,
    position: lsp::Position,
  ) -> Option<lsp::SignatureHelp> {
    let offset = self.offset(position);

    let form =
      self
        .token(offset, |_| false)?
        .parent_ancestors()
        .find(|node| {
          let span = Span::from(node.text_range());

          node.kind() == SyntaxKind::Form
            && span.start < offset
            && offset < span.end
        })?;

    let mut elements = Self::elements(&form)
      .filter(|element| element.kind() != SyntaxKind::Closer);

    let head = Span::from(elements.next()?.text_range());

    if offset <= head.end {
      return None;
    }

    let arguments = elements
      .take_while(|element| usize::from(element.text_range().start()) <= offset)
      .collect::<Vec<SyntaxElement>>();

    let (label, description) = self.current()?.signature_at(head.end)?;

    let parameters = Self::elements(&Parse::new(&label).root().first_child()?)
      .filter(|element| element.kind() != SyntaxKind::Closer)
      .skip(1)
      .collect::<Vec<SyntaxElement>>();

    let active = Self::active_parameter(&arguments, &parameters, offset);

    let parameters = parameters
      .iter()
      .map(|element| lsp::ParameterInformation {
        documentation: None,
        label: lsp::ParameterLabel::Simple(element.to_string()),
      })
      .collect::<Vec<lsp::ParameterInformation>>();

    Some(lsp::SignatureHelp {
      active_parameter: Some(u32::try_from(active).unwrap()),
      active_signature: Some(0),
      signatures: vec![lsp::SignatureInformation {
        active_parameter: None,
        documentation: (!description.is_empty())
          .then_some(lsp::Documentation::String(description)),
        label,
        parameters: Some(parameters),
      }],
    })
  }

  pub(crate) fn source(&self) -> &str {
    self.text.source()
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

  fn token(
    &self,
    offset: usize,
    skip: impl Fn(SyntaxKind) -> bool,
  ) -> Option<SyntaxToken> {
    self
      .parse
      .root()
      .token_at_offset(u32::try_from(offset).unwrap().into())
      .max_by_key(|token| !skip(token.kind()))
  }

  fn token_type(&self, token: &SyntaxToken) -> Option<lsp::SemanticTokenType> {
    if token
      .parent_ancestors()
      .any(|node| node.kind() == SyntaxKind::DatumComment)
    {
      return (token.kind() != SyntaxKind::Whitespace)
        .then_some(lsp::SemanticTokenType::COMMENT);
    }

    match token.kind() {
      SyntaxKind::Boolean | SyntaxKind::Nil => {
        Some(lsp::SemanticTokenType::KEYWORD)
      }
      SyntaxKind::Comment => Some(lsp::SemanticTokenType::COMMENT),
      SyntaxKind::Escape
      | SyntaxKind::RawString
      | SyntaxKind::StringClose
      | SyntaxKind::StringOpen
      | SyntaxKind::StringText => Some(lsp::SemanticTokenType::STRING),
      SyntaxKind::Float | SyntaxKind::Integer => {
        Some(lsp::SemanticTokenType::NUMBER)
      }
      SyntaxKind::Symbol => {
        let parent = token.parent()?.kind();

        if parent == SyntaxKind::Label {
          return Some(lsp::SemanticTokenType::PROPERTY);
        }

        let span = Span::from(token.text_range());

        let referent = self
          .current()
          .and_then(|program| program.referent(span.end))
          .filter(|(_, other)| other.start == span.start)
          .map(|(referent, _)| referent);

        match referent {
          Some(Referent::Builtin(_) | Referent::Member { .. }) => {
            Some(lsp::SemanticTokenType::FUNCTION)
          }
          Some(Referent::Symbol(symbol)) => {
            Some(match self.current()?.kind(symbol) {
              SymbolKind::Field => lsp::SemanticTokenType::PROPERTY,
              SymbolKind::Function => lsp::SemanticTokenType::FUNCTION,
              SymbolKind::Imported { .. } | SymbolKind::Variable => {
                lsp::SemanticTokenType::VARIABLE
              }
              SymbolKind::Label => lsp::SemanticTokenType::PARAMETER,
              SymbolKind::Macro => lsp::SemanticTokenType::MACRO,
              SymbolKind::Module { .. } => lsp::SemanticTokenType::NAMESPACE,
              SymbolKind::Structure => lsp::SemanticTokenType::STRUCT,
            })
          }
          None if matches!(parent, SyntaxKind::Accessor | SyntaxKind::Path) => {
            Some(lsp::SemanticTokenType::PROPERTY)
          }
          None => (fy_compiler::usage(token.text()).is_some()
            && Self::is_head(token))
          .then_some(lsp::SemanticTokenType::KEYWORD),
        }
      }
      _ => None,
    }
  }

  pub(crate) fn version(&self) -> i32 {
    self.version
  }
}
