use super::*;

pub(crate) struct Program {
  has_imports: bool,
  index: Index,
  modules: BTreeMap<String, ModuleFile>,
  names: Vec<(Span, Referent)>,
  problems: Vec<Problem>,
  source: String,
}

impl Program {
  pub(crate) fn completions(
    &self,
    source: &str,
    offset: usize,
  ) -> Vec<lsp::CompletionItem> {
    let word = functions::word(source, offset);

    if let Some((object, _)) = word.rsplit_once('.') {
      return self
        .index
        .symbols
        .iter()
        .find_map(|symbol| match &symbol.kind {
          SymbolKind::Module { path } if symbol.name == object => {
            self.modules.get(path)
          }
          _ => None,
        })
        .map_or_default(|file| {
          file
            .index
            .symbols
            .iter()
            .filter(|symbol| symbol.exported)
            .map(|symbol| Self::item(symbol, &file.source))
            .collect()
        });
    }

    let mut symbols = self
      .index
      .symbols
      .iter()
      .filter(|symbol| {
        symbol
          .scope
          .is_none_or(|scope| scope.start <= offset && offset <= scope.end)
          && symbol.kind != SymbolKind::Field
      })
      .collect::<Vec<&Symbol>>();

    symbols.sort_by_key(|symbol| {
      symbol
        .scope
        .map_or(usize::MAX, |scope| scope.end - scope.start)
    });

    let forms = fy_compiler::forms().map(|name| lsp::CompletionItem {
      detail: fy_compiler::usage(name).map(functions::usage),
      kind: Some(lsp::CompletionItemKind::KEYWORD),
      label: name.into(),
      ..lsp::CompletionItem::default()
    });

    let builtins = Builtin::ALL.iter().map(|builtin| lsp::CompletionItem {
      detail: Some(builtin.signature.into()),
      documentation: Some(lsp::Documentation::String(
        builtin.description.into(),
      )),
      kind: Some(lsp::CompletionItemKind::FUNCTION),
      label: builtin.name.into(),
      ..lsp::CompletionItem::default()
    });

    symbols
      .into_iter()
      .map(|symbol| Self::item(symbol, &self.source))
      .chain(forms)
      .chain(builtins)
      .fold(BTreeMap::new(), |mut items, item| {
        items.entry(item.label.clone()).or_insert(item);
        items
      })
      .into_values()
      .collect()
  }

  pub(crate) fn has_imports(&self) -> bool {
    self.has_imports
  }

  pub(crate) fn hover(&self, offset: usize) -> Option<(String, Span)> {
    let (referent, span) = self.referent(offset)?;

    let text = match &referent {
      Referent::Builtin(name) => {
        let builtin = Builtin::from_name(name)?;

        functions::markdown(builtin.signature, builtin.description)
      }
      Referent::Member { .. } | Referent::Symbol(_) => {
        let (file, symbol) = self.symbol(&referent)?;

        let source = file.map_or(&self.source, |file| &file.source);

        functions::markdown(
          &Self::signature(symbol, source),
          &functions::comment(source, symbol.definition.start),
        )
      }
    };

    Some((text, span))
  }

  pub(crate) fn is_private(&self, definition: Span) -> bool {
    self
      .index
      .symbols
      .iter()
      .any(|symbol| symbol.definition == definition && !symbol.exported)
  }

  fn item(symbol: &Symbol, source: &str) -> lsp::CompletionItem {
    let documentation = functions::comment(source, symbol.definition.start);

    lsp::CompletionItem {
      detail: symbol
        .signature
        .is_some()
        .then(|| Self::signature(symbol, source)),
      documentation: (!documentation.is_empty())
        .then_some(lsp::Documentation::String(documentation)),
      kind: Some(match symbol.kind {
        SymbolKind::Field => lsp::CompletionItemKind::FIELD,
        SymbolKind::Function | SymbolKind::Macro => {
          lsp::CompletionItemKind::FUNCTION
        }
        SymbolKind::Imported { .. }
        | SymbolKind::Label
        | SymbolKind::Variable => lsp::CompletionItemKind::VARIABLE,
        SymbolKind::Module { .. } => lsp::CompletionItemKind::MODULE,
        SymbolKind::Structure => lsp::CompletionItemKind::STRUCT,
      }),
      label: symbol.name.clone(),
      ..lsp::CompletionItem::default()
    }
  }

  pub(crate) fn kind(&self, symbol: SymbolId) -> &SymbolKind {
    &self.index.symbols[symbol].kind
  }

  pub(crate) fn new(
    module: &Module,
    source: String,
    path: Option<&Path>,
    workspace: &Workspace,
  ) -> Self {
    let mut project = Project::new(workspace, path, module);

    let analysis = fy_compiler::analyze(module, Origin::Main, &mut project);

    let warnings = fy_lint::run(module, &analysis, &project);

    let Analysis {
      errors,
      failures,
      index,
      ..
    } = analysis;

    let modules = project.into_modules();

    let errors = errors
      .into_iter()
      .filter(|error| {
        !matches!(
          &error.kind,
          CompileErrorKind::NotExported { module, .. }
            if modules.get(module).is_none_or(|file| file.failure.is_some())
        )
      })
      .map(|error| {
        let kind = if matches!(error.kind, CompileErrorKind::Undefined { .. }) {
          ProblemKind::Undefined
        } else {
          ProblemKind::Error
        };

        let message = iter::once(error.kind.to_string())
          .chain(error.notes().iter().map(Note::to_string))
          .collect::<Vec<String>>()
          .join("\n");

        Problem {
          kind,
          message,
          span: error.span,
        }
      });

    let failures = failures.into_iter().map(|(span, message)| Problem {
      kind: ProblemKind::Error,
      message,
      span,
    });

    let warnings = warnings.into_iter().map(|warning| Problem {
      kind: ProblemKind::Lint {
        name: warning.lint,
        unnecessary: warning.unnecessary,
      },
      message: warning.message,
      span: warning.span,
    });

    let mut problems = failures
      .chain(errors)
      .chain(warnings)
      .collect::<Vec<Problem>>();

    problems.sort_by_key(|problem| (problem.span.start, problem.span.end));

    let mut names = index
      .occurrences
      .iter()
      .map(|occurrence| (occurrence.span, occurrence.referent.clone()))
      .chain(
        index
          .symbols
          .entries()
          .map(|(id, symbol)| (symbol.definition, Referent::Symbol(id))),
      )
      .collect::<Vec<(Span, Referent)>>();

    names.sort_by_key(|(span, _)| (span.start, span.end));

    Self {
      has_imports: functions::imports(module).next().is_some(),
      index,
      modules,
      names,
      problems,
      source,
    }
  }

  pub(crate) fn problems(&self) -> impl Iterator<Item = &Problem> {
    self.problems.iter()
  }

  pub(crate) fn referent(&self, offset: usize) -> Option<(Referent, Span)> {
    let end = self.names.partition_point(|(span, _)| span.start <= offset);

    self.names[..end]
      .iter()
      .rev()
      .take_while(|(span, _)| offset <= span.end)
      .last()
      .map(|(span, referent)| (referent.clone(), *span))
  }

  pub(crate) fn rename(
    &self,
    offset: usize,
    name: &str,
    path: Option<&Path>,
    workspace: &Workspace,
  ) -> Result<Vec<Edit>, String> {
    let (symbol, _) = self.renameable(offset)?;

    let old = &self.index.symbols[symbol];

    let module = Parse::new(name).module();

    let is_name = module.is_some_and(|module| {
      matches!(
        module.data.as_slice(),
        [Datum { kind: DatumKind::Symbol(symbol), .. }] if symbol == name
      )
    });

    if !is_name || matches!(name, "_" | "else") {
      return Err(format!("`{name}` can't be used as a name"));
    }

    let mut edits = self
      .index
      .occurrences
      .iter()
      .filter(|occurrence| occurrence.referent == Referent::Symbol(symbol))
      .map(|occurrence| {
        if occurrence.shorthand {
          let end = occurrence.span.end + 1;

          Edit {
            span: Span::new(end, end),
            text: format!(" {name}"),
          }
        } else {
          Edit {
            span: occurrence.span,
            text: name.into(),
          }
        }
      })
      .collect::<Vec<Edit>>();

    if !self
      .index
      .occurrences
      .iter()
      .any(|occurrence| occurrence.span == old.definition)
    {
      edits.push(Edit {
        span: old.definition,
        text: name.into(),
      });
    }

    edits.sort_by_key(|edit| edit.span.start);

    let renamed = Edit::apply_all(&edits, &self.source);

    let conflict = || format!("`{name}` would clash with another name");

    let module = Parse::new(&renamed).module().ok_or_else(conflict)?;

    let after = Self::new(&module, renamed, path, workspace);

    let errors = |program: &Self| {
      program
        .problems
        .iter()
        .filter(|problem| !matches!(&problem.kind, ProblemKind::Lint { .. }))
        .count()
    };

    if errors(self) != errors(&after)
      || !self
        .index
        .occurrences
        .iter()
        .map(|occurrence| &occurrence.referent)
        .eq(
          after
            .index
            .occurrences
            .iter()
            .map(|occurrence| &occurrence.referent),
        )
    {
      return Err(conflict());
    }

    Ok(edits)
  }

  pub(crate) fn renameable(
    &self,
    offset: usize,
  ) -> Result<(SymbolId, Span), String> {
    let (referent, span) = self
      .referent(offset)
      .ok_or_else(|| "there is no name here".to_string())?;

    let Referent::Symbol(index) = referent else {
      return Err("only names from this file can be renamed".into());
    };

    let symbol = &self.index.symbols[index];

    match symbol.kind {
      SymbolKind::Field => Err("fields can't be renamed yet".into()),
      SymbolKind::Imported { .. } | SymbolKind::Module { .. } => {
        Err("only names from this file can be renamed".into())
      }
      SymbolKind::Label => {
        Err("labels can't be renamed, calls spell them out".into())
      }
      _ if symbol.exported => Err(format!(
        "`{}` is exported, other files may use it",
        symbol.name
      )),
      SymbolKind::Function
      | SymbolKind::Macro
      | SymbolKind::Structure
      | SymbolKind::Variable => Ok((index, span)),
    }
  }

  fn signature(symbol: &Symbol, source: &str) -> String {
    let Some(signature) = symbol.signature else {
      return symbol.name.clone();
    };

    let text = signature.text(source);

    match text.strip_prefix("(struct ") {
      Some(rest) if symbol.kind == SymbolKind::Structure => format!("({rest}"),
      _ => text.into(),
    }
  }

  pub(crate) fn signature_at(&self, offset: usize) -> Option<(String, String)> {
    let (referent, _) = self.referent(offset)?;

    if let Referent::Builtin(name) = &referent {
      let builtin = Builtin::from_name(name)?;

      return Some((builtin.signature.into(), builtin.description.into()));
    }

    let (file, symbol) = self.symbol(&referent)?;

    let source = file.map_or(&self.source, |file| &file.source);

    symbol.signature?;

    Some((
      Self::signature(symbol, source),
      functions::comment(source, symbol.definition.start),
    ))
  }

  fn symbol(
    &self,
    referent: &Referent,
  ) -> Option<(Option<&ModuleFile>, &Symbol)> {
    let member = |module: &str, name: &str| {
      let file = self.modules.get(module)?;

      Some((Some(file), file.exported(name)?))
    };

    match referent {
      Referent::Builtin(_) => None,
      Referent::Member { module, name } => member(module, name),
      Referent::Symbol(symbol) => {
        let symbol = &self.index.symbols[*symbol];

        match &symbol.kind {
          SymbolKind::Imported { module } => member(module, &symbol.name),
          _ => Some((None, symbol)),
        }
      }
    }
  }

  pub(crate) fn target<'a>(
    &'a self,
    referent: &Referent,
    path: &'a Path,
  ) -> Option<(&'a Path, Span)> {
    if let Referent::Symbol(symbol) = referent
      && let SymbolKind::Module { path } = &self.index.symbols[*symbol].kind
    {
      let path = self.modules.get(path)?.path.as_deref()?;

      return Some((path, Span::default()));
    }

    let (file, symbol) = self.symbol(referent)?;

    let path = match file {
      None => path,
      Some(file) => file.path.as_deref()?,
    };

    Some((path, symbol.definition))
  }

  pub(crate) fn uses(&self, path: &Path, target: (&Path, Span)) -> Vec<Span> {
    let definitions = self
      .index
      .symbols
      .entries()
      .map(|(id, symbol)| (Referent::Symbol(id), symbol.definition));

    let mut spans = self
      .index
      .occurrences
      .iter()
      .map(|occurrence| (occurrence.referent.clone(), occurrence.span))
      .chain(definitions)
      .filter(|(referent, _)| self.target(referent, path) == Some(target))
      .map(|(_, span)| span)
      .collect::<Vec<Span>>();

    spans.sort_by_key(|span| (span.start, span.end));

    spans.dedup();

    spans
  }
}
