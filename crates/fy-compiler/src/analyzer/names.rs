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
  ) -> Expression {
    fields.iter().fold(object, |object, name| {
      let span = object.span;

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
      Binding::Module(_) => {
        Self::fail(CompileErrorKind::ModuleValue { name: name.into() }, span)
      }
      Binding::Structure(index) => {
        Ok(ExpressionKind::Constant(Literal::Structure(index)))
      }
    }
  }

  pub(super) fn capture(
    &mut self,
    variable: &Rc<Variable>,
    span: Span,
  ) -> Result {
    variable.uses.update(|uses| uses + 1);

    if variable.function == self.functions.len() - 1 {
      return if variable.defined.get() {
        Ok(())
      } else {
        Self::fail(
          CompileErrorKind::UsedEarly {
            name: self.environment.name(variable.name).into(),
          },
          span,
        )
      };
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

  pub(super) fn is_builtin(&self, name: &str) -> bool {
    !self.scopes.iter().any(|scope| scope.contains_key(name))
      && !self.namespace.bindings.contains_key(name)
      && self.environment.is_builtin(name)
  }

  pub(super) fn lookup(&self, name: &str) -> Option<Reference> {
    if let Some(variable) =
      self.scopes.iter().rev().find_map(|scope| scope.get(name))
    {
      return Some(Reference::Variable(variable.clone()));
    }

    self
      .namespace
      .bindings
      .get(name)
      .cloned()
      .or_else(|| self.environment.resolve(name))
      .map(Reference::Binding)
  }

  pub(super) fn member(&mut self, module: &str, name: &str, object: Span) {
    let start = object.end + 1;

    self.index.occurrences.push(Occurrence {
      referent: Referent::Member {
        module: module.into(),
        name: name.into(),
      },
      shorthand: false,
      span: Span::new(start, start + name.len()),
    });
  }

  pub(super) fn occurrence(&mut self, name: &str, span: Span, shorthand: bool) {
    let referent = match self.lookup(name) {
      Some(Reference::Binding(_)) => match self.globals.get(name) {
        Some(symbol) => Referent::Symbol(*symbol),
        None => Referent::Builtin(name.into()),
      },
      Some(Reference::Variable(variable)) => match variable.symbol.get() {
        Some(symbol) => Referent::Symbol(symbol),
        None => return,
      },
      None => return,
    };

    let length = match referent {
      Referent::Symbol(symbol) => self.index.symbols[symbol].name.len(),
      _ => name.len(),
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

      self.member(&module, &fields[0], object.span);

      let binding = self.exported(&module, &fields[0], span)?;

      return Ok((
        Expression {
          kind: Self::binding(&fields[0], binding, span)?,
          span,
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
      DatumKind::Symbol(name) => name.clone(),
      _ => "(...)".into(),
    }
  }

  pub(super) fn symbol(
    &mut self,
    name: &str,
    span: Span,
  ) -> Result<ExpressionKind> {
    if matches!(name, "_" | "else") {
      return Self::fail(
        CompileErrorKind::Reserved { word: name.into() },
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
            CompileErrorKind::UsedEarly { name: name.into() },
            span,
          );
        }

        Self::binding(name, binding, span)
      }
      Some(Reference::Variable(variable)) => {
        self.capture(&variable, span)?;

        Ok(ExpressionKind::Variable(variable))
      }
      None => Self::fail(
        match CoreForm::from_name(name) {
          Some(form) => CompileErrorKind::Malformed {
            usage: form.usage(),
          },
          None => CompileErrorKind::Undefined { name: name.into() },
        },
        span,
      ),
    }
  }

  pub(super) fn symbol_global(
    &mut self,
    name: &str,
    span: Span,
    kind: SymbolKind,
    signature: Option<Span>,
  ) {
    self.globals.insert(name.into(), self.index.symbols.next());

    self.index.symbols.push(Symbol {
      definition: span,
      exported: false,
      kind,
      name: name.into(),
      scope: None,
      signature,
    });
  }
}
