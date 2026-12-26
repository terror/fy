use super::*;

pub(crate) struct Lowerer<'a, E: Environment> {
  pub(crate) defined: BTreeSet<GlobalId>,
  depth: usize,
  pub(crate) expander: Expander,
  pub(crate) failures: Vec<(Span, E::Error)>,
  pub(crate) pending: BTreeSet<Name>,
  pub(crate) reporter: Reporter,
  pub(crate) resolver: Resolver<'a, E>,
  pub(crate) scope: Span,
  pub(crate) tolerant: bool,
}

impl<'a, E: Environment> Lowerer<'a, E> {
  pub(crate) const MAX_DEPTH: usize = 256;

  fn access(&mut self, name: &str, object: Expression) -> ExpressionKind {
    ExpressionKind::Access {
      name: self.resolver.environment.intern(name),
      object: object.into(),
    }
  }

  pub(crate) fn accesses(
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

  pub(crate) fn arguments(
    &mut self,
    data: &[Datum],
  ) -> Result<Vec<(Argument, Expression)>> {
    data
      .iter()
      .map(|datum| match &datum.kind {
        DatumKind::Pair { key, label, value } => {
          let Key::Symbol(name) = key else {
            return Self::fail(
              CompileErrorKind::Unexpected { text: ":" },
              *label,
            );
          };

          let value = self.label_value(name, *label, value.as_deref())?;

          let name = self.resolver.environment.intern(&name.text);

          Ok((Argument::Label(name), value))
        }
        DatumKind::Spread(datum) => {
          Ok((Argument::Spread, self.expression(datum)))
        }
        _ => Ok((Argument::Positional, self.expression(datum))),
      })
      .collect()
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

  pub(crate) fn body(
    &mut self,
    data: &[Datum],
    span: Span,
  ) -> Result<Expression> {
    BodyLowerer::new(self).body(data, span)
  }

  pub(crate) fn declare_global(&mut self, name: Name) {
    let index = match self.resolver.namespace.bindings.get(&name) {
      Some(Binding::Global {
        assignable: true,
        index,
      }) => *index,
      _ => self.resolver.environment.global(&name.text),
    };

    if !self.resolver.environment.is_defined(index) {
      self.pending.insert(name.clone());
    }

    self.resolver.namespace.bindings.insert(
      name,
      Binding::Global {
        assignable: true,
        index,
      },
    );
  }

  pub(crate) fn entries(
    &mut self,
    data: &[Datum],
    misplaced: CompileErrorKind,
  ) -> Result<Vec<(Option<Literal>, Expression)>> {
    distinct_keys(data)?;

    if let Some(datum) = data.iter().find(|datum| {
      !matches!(datum.kind, DatumKind::Pair { .. } | DatumKind::Spread(_))
    }) {
      return Self::fail(misplaced, datum.span);
    }

    data
      .iter()
      .map(|datum| match &datum.kind {
        DatumKind::Pair { key, label, value } => {
          let value = match key {
            Key::Symbol(name) => {
              self.label_value(name, *label, value.as_deref())?
            }
            _ => self.expression(value.as_deref().unwrap()),
          };

          Ok((Some(Literal::from(key)), value))
        }
        DatumKind::Spread(datum) => Ok((None, self.expression(datum))),
        _ => unreachable!("entries are pairs or spreads"),
      })
      .collect()
  }

  pub(crate) fn expanding<T>(
    &mut self,
    expansion: Option<Rc<Expansion>>,
    f: impl FnOnce(&mut Self) -> Result<T>,
  ) -> Result<T> {
    let outer = mem::replace(&mut self.expander.expansion, expansion);

    let result = match f(self) {
      Ok(value) => Ok(value),
      Err(error) => Err(self.expander.locate(error)),
    };

    self.expander.expansion = outer;

    result
  }

  pub(crate) fn expression(&mut self, datum: &Datum) -> Expression {
    self.depth += 1;

    let kind = self
      .isolate(datum.span, |this| {
        if this.depth > Self::MAX_DEPTH {
          return Self::fail(CompileErrorKind::Nested, datum.span);
        }

        this.expression_kind(datum)
      })
      .unwrap_or_else(|error| {
        self.report(error);
        ExpressionKind::Constant(Literal::Nil)
      });

    self.depth -= 1;

    Expression {
      kind,
      span: datum.span,
    }
  }

  fn expression_kind(&mut self, datum: &Datum) -> Result<ExpressionKind> {
    let span = datum.span;

    let kind = match &datum.kind {
      DatumKind::Accessor(name) => ExpressionKind::Constant(Literal::Accessor(
        self.resolver.environment.intern(name),
      )),
      DatumKind::Arm { .. } => {
        return Self::fail(CompileErrorKind::Unexpected { text: "=>" }, span);
      }
      DatumKind::Boolean(value) => {
        ExpressionKind::Constant(Literal::Boolean(*value))
      }
      DatumKind::Ellipsis => {
        return Self::fail(CompileErrorKind::Unexpected { text: "..." }, span);
      }
      DatumKind::Float(value) => {
        ExpressionKind::Constant(Literal::Float(*value))
      }
      DatumKind::Form(items) => {
        if items.is_empty() {
          return Self::fail(CompileErrorKind::EmptyForm, span);
        }

        if let Some((form, items)) = self.resolver.core(datum) {
          if form.placement() != Placement::Anywhere {
            return Self::fail(
              CompileErrorKind::Misplaced { form: form.name() },
              span,
            );
          }

          form.lower(self, items, span)?
        } else if let Some((expansion, datum)) =
          self.expander.expand(&mut self.resolver, datum)?
        {
          self.expanding(Some(expansion), |this| {
            Ok(this.expression(&datum).kind)
          })?
        } else {
          CallLowerer::new(self).call(items)?
        }
      }
      DatumKind::Integer(value) => {
        ExpressionKind::Constant(Literal::Integer(*value))
      }
      DatumKind::List(items) => ExpressionKind::List(self.arguments(items)?),
      DatumKind::Map(items) => {
        ExpressionKind::Map(self.entries(items, CompileErrorKind::MapEntry)?)
      }
      DatumKind::Nil => ExpressionKind::Constant(Literal::Nil),
      DatumKind::Pair { .. } => {
        return Self::fail(CompileErrorKind::Unexpected { text: ":" }, span);
      }
      DatumKind::Path { fields, object } => {
        let (object, fields) = self.path(object, fields, span)?;

        self.accesses(object, fields, span).kind
      }
      DatumKind::Prefixed { datum, prefix } => match prefix {
        Prefix::Quasiquote => Quoter::new(self).quasiquote(datum)?,
        Prefix::Quote => {
          ExpressionKind::Constant(Quoter::new(self).quote(datum)?)
        }
        Prefix::Splice | Prefix::Unquote => {
          return Self::fail(
            CompileErrorKind::Unexpected {
              text: prefix.text(),
            },
            span,
          );
        }
      },
      DatumKind::Spread(_) => {
        return Self::fail(CompileErrorKind::Unexpected { text: "&" }, span);
      }
      DatumKind::String(segments) => match segments.as_slice() {
        [] => ExpressionKind::Constant(Literal::String(String::new())),
        [Segment::Text(text)] => {
          ExpressionKind::Constant(Literal::String(text.clone()))
        }
        segments => ExpressionKind::Interpolate(
          segments
            .iter()
            .map(|segment| match segment {
              Segment::Hole(datum) => self.expression(datum),
              Segment::Text(text) => Expression {
                kind: ExpressionKind::Constant(Literal::String(text.clone())),
                span,
              },
            })
            .collect::<Vec<Expression>>(),
        ),
      },
      DatumKind::Symbol(name) => {
        self.resolver.occurrence(name, span, false);
        self.symbol(name, span)?
      }
    };

    Ok(kind)
  }

  pub(crate) fn expressions(&mut self, data: &[Datum]) -> Vec<Expression> {
    data.iter().map(|datum| self.expression(datum)).collect()
  }

  fn fail<T>(kind: CompileErrorKind, span: Span) -> Result<T> {
    Err(CompileError::new(kind, span))
  }

  fn field_span(object: Span, name: &str, path: Span) -> Span {
    let end = object.end + 1 + name.len();

    if object.start == path.start && end <= path.end {
      Span::new(object.start, end)
    } else {
      path
    }
  }

  pub(crate) fn isolate<T>(
    &mut self,
    scope: Span,
    f: impl FnOnce(&mut Self) -> Result<T>,
  ) -> Result<T> {
    let functions = self.resolver.functions.len();

    let scopes = self.resolver.scopes.len();

    let outer = mem::replace(&mut self.scope, scope);

    let result = grow(|| f(self));

    self.resolver.functions.truncate(functions);
    self.resolver.scopes.truncate(scopes);
    self.scope = outer;

    result
  }

  fn label_value(
    &mut self,
    name: &Name,
    label: Span,
    value: Option<&Datum>,
  ) -> Result<Expression> {
    if let Some(value) = value {
      Ok(self.expression(value))
    } else {
      self.resolver.occurrence(name, label, true);

      Ok(Expression {
        kind: self.symbol(name, label)?,
        span: label,
      })
    }
  }

  pub(crate) fn new(
    environment: &'a mut E,
    namespace: Namespace,
    origin: Origin,
    tolerant: bool,
  ) -> Self {
    Self {
      defined: BTreeSet::new(),
      depth: 0,
      expander: Expander::new(),
      failures: Vec::new(),
      pending: BTreeSet::new(),
      reporter: Reporter::new(),
      resolver: Resolver::new(environment, namespace, origin),
      scope: Span::default(),
      tolerant,
    }
  }

  pub(crate) fn path<'d>(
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

      let binding = self.resolver.exported(&module, &fields[0], span)?;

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

  pub(crate) fn report(&mut self, error: CompileError) {
    let error = self.expander.locate(error);

    self.reporter.report(error);
  }

  pub(crate) fn scoped<T>(
    &mut self,
    variables: BTreeMap<Name, Rc<Variable>>,
    f: impl FnOnce(&mut Self) -> Result<T>,
  ) -> Result<T> {
    self.isolate(self.scope, |this| {
      this.resolver.scopes.push(variables);
      f(this)
    })
  }

  fn symbol(&mut self, name: &Name, span: Span) -> Result<ExpressionKind> {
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

  pub(crate) fn tested(
    &mut self,
    usage: &'static str,
    items: &[Datum],
    span: Span,
  ) -> Result<(Expression, Expression)> {
    let Some((test, body)) = items.split_first() else {
      return Err(CompileError::new(
        CompileErrorKind::Malformed { usage },
        span,
      ));
    };

    Ok((self.expression(test), self.body(body, span)?))
  }

  pub(crate) fn variables<'d>(
    &mut self,
    data: impl Iterator<Item = &'d Datum>,
    hoisted: bool,
  ) -> Result<BTreeMap<Name, Rc<Variable>>> {
    let mut names = Names::new();

    for datum in data {
      pattern_names(datum, &mut names)?;
    }

    self.resolver.create(names, hoisted, self.scope)
  }
}
