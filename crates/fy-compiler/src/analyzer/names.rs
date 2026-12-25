use super::*;

impl<E: Environment> Analyzer<'_, E> {
  fn access(&mut self, name: &str, object: Expression) -> ExpressionKind {
    ExpressionKind::Access {
      name: self.environment.intern(name),
      object: object.into(),
    }
  }

  pub(super) fn accesses(
    &mut self,
    object: Expression,
    fields: &[String],
    path: Span,
  ) -> Expression {
    fields.iter().fold(object, |object, name| {
      let span = Self::field_span(object.span, name, path);

      Expression {
        kind: self.access(name, object),
        span,
      }
    })
  }

  fn binding(
    name: &str,
    binding: Binding,
    span: Span,
  ) -> Result<ExpressionKind> {
    match binding {
      Binding::Global { index, .. } => Ok(ExpressionKind::Global(index)),
      Binding::Host => {
        Self::fail(CompileErrorKind::HostValue { name: name.into() }, span)
      }
      Binding::Macro(_) => {
        Self::fail(CompileErrorKind::MacroValue { name: name.into() }, span)
      }
      Binding::Module(_) => {
        Self::fail(CompileErrorKind::ModuleValue { name: name.into() }, span)
      }
      Binding::Structure(index) => {
        Ok(ExpressionKind::Constant(Literal::Structure(index)))
      }
    }
  }

  fn bound(&self, name: &Name, origin: &Origin) -> Option<Binding> {
    let binding = if *origin == self.origin {
      self.namespace.bindings.get(name).cloned()
    } else {
      match origin {
        Origin::Main | Origin::Prelude => None,
        Origin::Module(module) => self
          .environment
          .namespace(module)
          .and_then(|namespace| namespace.bindings.get(name))
          .map(Self::imported),
      }
    };

    binding.or_else(|| {
      let (mark, name) = name.unmark()?;

      self.bound(&name, self.environment.origin(mark))
    })
  }
  pub(super) fn capture(
    &mut self,
    variable: &Rc<Variable>,
    span: Span,
  ) -> Result {
    variable.uses.update(|uses| uses + 1);

    let local = variable.function == self.functions.len() - 1;

    if !variable.defined.get() && (local || !variable.hoisted) {
      return Self::fail(
        CompileErrorKind::UsedEarly {
          name: self.environment.name(variable.name).into(),
        },
        span,
      );
    }

    if local {
      return Ok(());
    }

    variable.captured.set(true);

    if !variable.defined.get() {
      variable.early.set(true);
    }

    for captures in &mut self.functions[variable.function + 1..] {
      if !captures.iter().any(|capture| Rc::ptr_eq(capture, variable)) {
        captures.push(variable.clone());
      }
    }

    Ok(())
  }

  fn field_span(object: Span, name: &str, path: Span) -> Span {
    let end = object.end + 1 + name.len();

    if object.start == path.start && end <= path.end {
      Span::new(object.start, end)
    } else {
      path
    }
  }

  pub(super) fn is_builtin(&self, name: &Name) -> bool {
    self.scopes.get(name).is_none()
      && self.bound(name, &self.origin).is_none()
      && self.environment.is_builtin(&name.text)
  }

  pub(super) fn lookup(&self, name: &Name) -> Option<Reference> {
    if let Some(variable) = self.scopes.get(name) {
      return Some(Reference::Variable(variable.clone()));
    }

    self
      .bound(name, &self.origin)
      .or_else(|| self.environment.resolve(&name.text))
      .map(Reference::Binding)
  }

  pub(super) fn member(
    &mut self,
    module: &str,
    name: &str,
    object: &Datum,
    span: Span,
  ) {
    if object.span.start != span.start
      || matches!(&object.kind, DatumKind::Symbol(name) if !name.marks.is_empty())
    {
      return;
    }

    let start = object.span.end + 1;

    self.index.occurrences.push(Occurrence {
      referent: Referent::Member {
        module: module.into(),
        name: name.into(),
      },
      shorthand: false,
      span: Span::new(start, start + name.len()),
    });
  }

  pub(super) fn occurrence(
    &mut self,
    name: &Name,
    span: Span,
    shorthand: bool,
  ) {
    if !name.marks.is_empty() {
      return;
    }

    let referent = match self.lookup(name) {
      Some(Reference::Binding(_)) => match self.globals.get(name) {
        Some(symbol) => Referent::Symbol(*symbol),
        None => Referent::Builtin(name.text.clone()),
      },
      Some(Reference::Variable(variable)) => match variable.symbol.get() {
        Some(symbol) => Referent::Symbol(symbol),
        None => return,
      },
      None => return,
    };

    let length = match referent {
      Referent::Symbol(symbol) => self.index.symbols[symbol].name.len(),
      _ => name.text.len(),
    };

    self.index.occurrences.push(Occurrence {
      referent,
      shorthand,
      span: Span::new(span.start, span.start + length),
    });
  }

  pub(super) fn path<'d>(
    &mut self,
    object: &Datum,
    fields: &'d [String],
    span: Span,
  ) -> Result<(Expression, &'d [String])> {
    if let DatumKind::Symbol(name) = &object.kind
      && let Some(Reference::Binding(Binding::Module(module))) =
        self.lookup(name)
    {
      self.occurrence(name, object.span, false);

      self.member(&module, &fields[0], object, span);

      let binding = self.exported(&module, &fields[0], span)?;

      let member = Self::field_span(object.span, &fields[0], span);

      return Ok((
        Expression {
          kind: Self::binding(&fields[0], binding, span)?,
          span: member,
        },
        &fields[1..],
      ));
    }

    Ok((self.expression(object), fields))
  }

  pub(super) fn path_name(datum: &Datum) -> String {
    match &datum.kind {
      DatumKind::Path { fields, object } => {
        format!("{}.{}", Self::path_name(object), fields.join("."))
      }
      DatumKind::Symbol(name) => name.to_string(),
      _ => "(...)".into(),
    }
  }

  pub(super) fn symbol(
    &mut self,
    name: &Name,
    span: Span,
  ) -> Result<ExpressionKind> {
    if matches!(name.text.as_str(), "_" | "else") {
      return Self::fail(
        CompileErrorKind::Reserved {
          word: name.to_string(),
        },
        span,
      );
    }

    match self.lookup(name) {
      Some(Reference::Binding(binding)) => {
        if self.functions.len() == 1
          && self.pending.contains(name)
          && matches!(binding, Binding::Global { .. })
        {
          return Self::fail(
            CompileErrorKind::UsedEarly {
              name: name.to_string(),
            },
            span,
          );
        }

        Self::binding(&name.text, binding, span)
      }
      Some(Reference::Variable(variable)) => {
        self.capture(&variable, span)?;

        Ok(ExpressionKind::Variable(variable))
      }
      None => Self::fail(
        match CoreForm::from_name(&name.text) {
          Some(form) => CompileErrorKind::Malformed {
            usage: form.usage(),
          },
          None => self.undefined(name),
        },
        span,
      ),
    }
  }

  pub(super) fn symbol_global(
    &mut self,
    name: &Name,
    span: Span,
    kind: SymbolKind,
    signature: Option<Span>,
  ) {
    if !name.marks.is_empty() {
      return;
    }

    let symbol = self.index.symbols.push(Symbol {
      definition: span,
      exported: false,
      kind,
      name: name.to_string(),
      scope: None,
      signature,
    });

    self.globals.insert(name.clone(), symbol);
  }

  pub(super) fn undefined(&self, name: &Name) -> CompileErrorKind {
    let names = self
      .scopes
      .names()
      .chain(self.namespace.bindings.keys())
      .filter(|name| name.marks.is_empty())
      .map(Name::to_string)
      .chain(self.environment.known())
      .chain(CoreForm::ALL.iter().map(|form| form.name().into()));

    CompileErrorKind::Undefined {
      name: name.to_string(),
      suggestion: Suggestion::closest(&name.text, names),
    }
  }
}
