use super::*;

impl<E: Environment> Analyzer<'_, E> {
  fn access(&mut self, name: &str, object: Expression) -> ExpressionKind {
    ExpressionKind::Access {
      name: self.resolver.environment.intern(name),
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

  fn field_span(object: Span, name: &str, path: Span) -> Span {
    let end = object.end + 1 + name.len();

    if object.start == path.start && end <= path.end {
      Span::new(object.start, end)
    } else {
      path
    }
  }

  pub(super) fn path<'d>(
    &mut self,
    object: &Datum,
    fields: &'d [String],
    span: Span,
  ) -> Result<(Expression, &'d [String])> {
    if let DatumKind::Symbol(name) = &object.kind
      && let Some(Reference::Binding(Binding::Module(module))) =
        self.resolver.lookup(name)
    {
      self.resolver.occurrence(name, object.span, false);

      self.resolver.member(&module, &fields[0], object, span);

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

    match self.resolver.lookup(name) {
      Some(Reference::Binding(binding)) => {
        if self.resolver.functions.len() == 1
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
        self.resolver.capture(&variable, span)?;

        Ok(ExpressionKind::Variable(variable))
      }
      None => Self::fail(
        match CoreForm::from_name(&name.text) {
          Some(form) => CompileErrorKind::Malformed {
            usage: form.usage(),
          },
          None => self.resolver.undefined(name),
        },
        span,
      ),
    }
  }
}
