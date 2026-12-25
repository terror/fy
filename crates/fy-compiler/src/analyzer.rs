use super::*;

pub(crate) struct Analyzer<'a, E: Environment> {
  budget: usize,
  pub(crate) defined: BTreeSet<GlobalId>,
  definitions: Vec<Definition>,
  depth: usize,
  errors: Vec<CompileError>,
  expansion: Option<Rc<Expansion>>,
  pub(crate) failures: Vec<(Span, E::Error)>,
  pub(crate) pending: BTreeSet<Name>,
  pub(crate) resolver: Resolver<'a, E>,
  runaway: bool,
  pub(crate) scope: Span,
  tolerant: bool,
  transformers: Vec<Rc<Transformer>>,
}

impl<'a, E: Environment> Analyzer<'a, E> {
  const BUDGET: usize = 1 << 20;
  pub(crate) const MAX_DEPTH: usize = 256;
  const MAX_EXPANSIONS: usize = 128;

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

  pub(crate) fn analyze(
    mut self,
    module: &Module,
    locals: &[String],
  ) -> (Lambda, Analysis<E::Error>) {
    self.resolver.functions.push(Vec::new());

    let positional = self.locals(locals);

    let mut level = Level::Top(BTreeSet::new());

    let statements = self.unfold(
      Self::statements(module.data.iter().map(Cow::Borrowed).collect(), None),
      &mut level,
      &mut BTreeSet::new(),
    );

    let mut statements = if self.tolerant || self.failures.is_empty() {
      statements
    } else {
      Vec::new()
    };

    if let Level::Top(mut declared) = level {
      statements.retain(|Statement { datum, expansion }| {
        let result = self.expanding(expansion.clone(), |this| {
          this.declare(datum, &mut declared)
        });

        let Err(error) = result else {
          return true;
        };

        self.report(error);

        !matches!(self.resolver.core(datum), Some((CoreForm::Struct, _)))
      });
    }

    let mut expressions = Vec::new();

    for Statement { datum, expansion } in &statements {
      self.transformers.clear();

      let result = self.expanding(expansion.clone(), |this| {
        this.isolate(datum.span, |this| this.statement(datum))
      });

      match result {
        Ok(expression) => {
          self.record(datum, &expression);
          expressions.push(expression);
        }
        Err(error) => self.report(error),
      }
    }

    self.finish(expressions, positional)
  }

  fn arguments(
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
    let statements = self.unfold(
      Self::statements(
        data.iter().map(Cow::Borrowed).collect(),
        self.expansion.as_ref(),
      ),
      &mut Level::Body,
      &mut BTreeSet::new(),
    );

    let names = self.body_names(&statements)?;

    let variables = self.resolver.create(names, true, self.scope)?;

    for Statement { datum, .. } in &statements {
      if let Some((CoreForm::Define, [target, ..])) = self.resolver.core(datum)
        && let DatumKind::Form(items) = &target.kind
        && is_function(target)
        && let DatumKind::Symbol(name) = &items[0].kind
        && let Some(symbol) = variables[name].symbol.get()
      {
        let symbol = &mut self.resolver.index.symbols[symbol];
        symbol.kind = SymbolKind::Function;
        symbol.signature = Some(target.span);
      }
    }

    let mut expressions = self.scoped(variables.clone(), |this| {
      statements
        .iter()
        .map(|Statement { datum, expansion }| {
          this.expanding(expansion.clone(), |this| {
            match this.resolver.core(datum) {
              Some((CoreForm::Define, items)) => {
                DefineForm::local(this, items, datum.span)
              }
              _ => Ok(this.expression(datum)),
            }
          })
        })
        .collect::<Result<Vec<Expression>>>()
    })?;

    if variables.is_empty() && expressions.len() == 1 {
      return Ok(expressions.pop().unwrap());
    }

    Ok(Expression {
      kind: ExpressionKind::Block {
        expressions,
        variables: variables.into_values().collect(),
      },
      span,
    })
  }

  fn body_names(&mut self, statements: &[Statement]) -> Result<Names> {
    let mut names = Names::new();

    for Statement { datum, expansion } in statements {
      self.expanding(expansion.clone(), |this| {
        match this.resolver.core(datum) {
          Some((CoreForm::Define, [target, ..])) => {
            names.extend(target_names(target)?);
          }
          Some((form, _)) if form.placement() == Placement::Top => {
            return Self::fail(
              CompileErrorKind::TopLevel { form: form.name() },
              datum.span,
            );
          }
          _ => {}
        }

        Ok(())
      })?;
    }

    Ok(names)
  }

  fn builtin_call(
    &mut self,
    function: &Datum,
    arguments: &[Datum],
  ) -> Option<ExpressionKind> {
    let DatumKind::Symbol(name) = &function.kind else {
      return None;
    };

    let plain = !arguments.iter().any(|datum| {
      matches!(datum.kind, DatumKind::Pair { .. } | DatumKind::Spread(_))
    });

    if !plain || !self.resolver.is_builtin(name) {
      return None;
    }

    if let Some(operator) = Operator::from_name(&name.text)
      && (arguments.len() == 2 || arguments.len() > 2 && operator.is_variadic())
    {
      self.resolver.occurrence(name, function.span, false);

      return Some(match arguments {
        [left, right] => ExpressionKind::Binary {
          left: self.expression(left).into(),
          operator,
          right: self.expression(right).into(),
        },
        _ => ExpressionKind::Fold {
          arguments: self.expressions(arguments),
          operator,
        },
      });
    }

    let intrinsic = Intrinsic::from_name(&name.text)
      .filter(|intrinsic| arguments.len() == intrinsic.arity())?;

    self.resolver.occurrence(name, function.span, false);

    Some(ExpressionKind::Intrinsic {
      arguments: self.expressions(arguments),
      intrinsic,
    })
  }

  fn call(&mut self, items: &[Datum]) -> Result<ExpressionKind> {
    let (function, arguments) = items.split_first().unwrap();

    if let Some(kind) = self.builtin_call(function, arguments) {
      return Ok(kind);
    }

    if let DatumKind::Path { fields, object } = &function.kind {
      let (object, fields) = self.path(object, fields, function.span)?;

      let Some((name, fields)) = fields.split_last() else {
        return Ok(ExpressionKind::Call {
          arguments: self.arguments(arguments)?,
          function: object.into(),
        });
      };

      let object = self.accesses(object, fields, function.span);

      return Ok(ExpressionKind::Invoke {
        arguments: self.arguments(arguments)?,
        name: self.resolver.environment.intern(name),
        object: object.into(),
      });
    }

    if matches!(function.kind, DatumKind::List(_) | DatumKind::Map(_)) {
      return Self::fail(CompileErrorKind::NotCallable, function.span);
    }

    Ok(ExpressionKind::Call {
      function: self.expression(function).into(),
      arguments: self.arguments(arguments)?,
    })
  }

  fn declare(
    &mut self,
    datum: &Datum,
    declared: &mut BTreeSet<Name>,
  ) -> Result {
    if let Some((form, items)) = self.resolver.core(datum) {
      form.declare(self, items, datum.span, declared)?;
    }

    Ok(())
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

  fn error(kind: CompileErrorKind, span: Span) -> CompileError {
    CompileError::new(kind, span)
  }

  fn expand(
    &mut self,
    datum: &Datum,
  ) -> Result<Option<(Rc<Expansion>, Datum)>> {
    let DatumKind::Form(items) = &datum.kind else {
      return Ok(None);
    };

    let Some((head, items)) = items.split_first() else {
      return Ok(None);
    };

    let Some(transformer) = self.transformer(head) else {
      return Ok(None);
    };

    self.transformers.push(transformer.clone());

    let span = datum.span;

    self.runaway = self.expansion.as_ref().is_some_and(|expansion| {
      self.runaway || expansion.depth >= Self::MAX_EXPANSIONS
    });

    if self.runaway {
      return Self::fail(CompileErrorKind::MacroDepth, span);
    }

    let Some((rule, fragments)) = transformer
      .rules
      .iter()
      .find_map(|rule| Some((rule, rule.matches(items)?)))
    else {
      return Self::fail(
        CompileErrorKind::MacroArguments {
          usage: transformer
            .rules
            .iter()
            .map(|rule| format!("`{}`", rule.usage(&transformer.name)))
            .collect::<Vec<String>>()
            .join(" or "),
        },
        span,
      );
    };

    let mark = self.resolver.environment.mark(&transformer.origin);

    let mut data = Expander {
      budget: &mut self.budget,
      mark,
      span,
    }
    .expand(&rule.template, &fragments)?;

    let expanded = if data.len() == 1 {
      data.pop().unwrap()
    } else {
      let mark = self.resolver.environment.mark(&Origin::Prelude);

      let begin = Datum {
        kind: DatumKind::Symbol(Name::from(CoreForm::Begin.name()).mark(mark)),
        span,
      };

      Datum {
        kind: DatumKind::Form(iter::once(begin).chain(data).collect()),
        span,
      }
    };

    if expanded.measure().depth > Self::MAX_DEPTH {
      return Self::fail(CompileErrorKind::MacroDepth, span);
    }

    Ok(Some((
      Expansion::new(&transformer.name, self.expansion.clone()),
      expanded,
    )))
  }

  fn expanding<T>(
    &mut self,
    expansion: Option<Rc<Expansion>>,
    f: impl FnOnce(&mut Self) -> Result<T>,
  ) -> Result<T> {
    let outer = mem::replace(&mut self.expansion, expansion);

    let result = f(self).map_err(|error| self.locate(error));

    self.expansion = outer;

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

          form.analyze(self, items, span)?
        } else if let Some((expansion, datum)) = self.expand(datum)? {
          self.expanding(Some(expansion), |this| {
            Ok(this.expression(&datum).kind)
          })?
        } else {
          self.call(items)?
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
    Err(Self::error(kind, span))
  }

  fn field_span(object: Span, name: &str, path: Span) -> Span {
    let end = object.end + 1 + name.len();

    if object.start == path.start && end <= path.end {
      Span::new(object.start, end)
    } else {
      path
    }
  }

  fn finish(
    mut self,
    expressions: Vec<Expression>,
    positional: Vec<Pattern>,
  ) -> (Lambda, Analysis<E::Error>) {
    self
      .errors
      .sort_by_key(|error| (error.span.start, error.span.end));

    self.errors.dedup();

    self
      .resolver
      .index
      .occurrences
      .sort_by_key(|occurrence| (occurrence.span.start, occurrence.span.end));

    self.resolver.index.occurrences.dedup();

    for name in &self.resolver.namespace.exports {
      if let Some(symbol) = self.resolver.globals.get(name) {
        self.resolver.index.symbols[*symbol].exported = true;
      }
    }

    let span = Span::new(0, 0);

    let body = Expression {
      kind: ExpressionKind::Block {
        expressions,
        variables: Vec::new(),
      },
      span,
    };

    (
      Lambda {
        body: body.into(),
        captures: Vec::new(),
        labels: Vec::new(),
        name: String::new(),
        names: Vec::new(),
        positional,
        rest: None,
      },
      Analysis {
        defined: self.defined,
        definitions: self.definitions,
        errors: self.errors,
        failures: self.failures,
        index: self.resolver.index,
        namespace: self.resolver.namespace,
        warnings: Vec::new(),
      },
    )
  }

  fn flatten<'d>(
    &self,
    statements: Vec<Statement<'d>>,
    defined: &mut BTreeSet<Name>,
  ) -> Vec<Statement<'d>> {
    for Statement { datum, .. } in &statements {
      let names = match self.resolver.core(datum) {
        Some((CoreForm::Define | CoreForm::DefineOnce, [target, ..])) => {
          target_names(target).unwrap_or_default()
        }
        _ => Names::new(),
      };

      defined.extend(names.into_iter().map(|(name, _)| name));
    }

    statements
      .into_iter()
      .flat_map(|statement| {
        if Self::is_shadowed(&statement.datum, defined)
          || !matches!(
            self.resolver.core(&statement.datum),
            Some((CoreForm::Begin, items)) if !items.is_empty()
          )
        {
          return vec![statement];
        }

        let Statement { datum, expansion } = statement;

        let items = match datum {
          Cow::Borrowed(Datum {
            kind: DatumKind::Form(items),
            ..
          }) => items[1..].iter().map(Cow::Borrowed).collect(),
          Cow::Owned(Datum {
            kind: DatumKind::Form(items),
            ..
          }) => items.into_iter().skip(1).map(Cow::Owned).collect(),
          _ => unreachable!("core forms are forms"),
        };

        self.flatten(Self::statements(items, expansion.as_ref()), defined)
      })
      .collect()
  }

  fn is_shadowed(datum: &Datum, defined: &BTreeSet<Name>) -> bool {
    matches!(
      &datum.kind,
      DatumKind::Form(items) if matches!(
        items.first(),
        Some(Datum { kind: DatumKind::Symbol(name), .. })
          if defined.contains(name)
      )
    )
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

  fn locals(&mut self, names: &[String]) -> Vec<Pattern> {
    let function = self.resolver.functions.len() - 1;

    let variables = names
      .iter()
      .map(|name| {
        let variable = Variable::new(
          self.resolver.environment.intern(name),
          function,
          false,
        );

        variable.defined.set(true);

        (Name::from(name.as_str()), variable)
      })
      .collect::<Vec<(Name, Rc<Variable>)>>();

    let patterns = variables
      .iter()
      .map(|(_, variable)| Pattern::Variable(variable.clone()))
      .collect();

    self.resolver.scopes.push(variables.into_iter().collect());

    patterns
  }

  fn locate(&self, error: CompileError) -> CompileError {
    if error.expansion.is_none() {
      CompileError {
        expansion: self.expansion.clone(),
        ..error
      }
    } else {
      error
    }
  }

  pub(crate) fn new(
    environment: &'a mut E,
    namespace: Namespace,
    origin: Origin,
    tolerant: bool,
  ) -> Self {
    Self {
      budget: Self::BUDGET,
      defined: BTreeSet::new(),
      definitions: Vec::new(),
      depth: 0,
      errors: Vec::new(),
      expansion: None,
      failures: Vec::new(),
      pending: BTreeSet::new(),
      resolver: Resolver::new(environment, namespace, origin),
      runaway: false,
      scope: Span::default(),
      tolerant,
      transformers: Vec::new(),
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

  fn prepare(
    &mut self,
    datum: &Datum,
    declared: &mut BTreeSet<Name>,
  ) -> Result {
    if let Some((form, items)) = self.resolver.core(datum) {
      form.prepare(self, items, datum.span, declared)?;
    }

    Ok(())
  }

  fn record(&mut self, datum: &Datum, expression: &Expression) {
    let ExpressionKind::Define {
      index,
      once: false,
      value,
    } = &expression.kind
    else {
      return;
    };

    if self.transformers.is_empty()
      || !matches!(
        &value.kind,
        ExpressionKind::Lambda(lambda) if lambda.captures.is_empty()
      )
    {
      return;
    }

    let Some((_, [target, ..])) = self.resolver.core(datum) else {
      return;
    };

    let Ok(names) = target_names(target) else {
      return;
    };

    self
      .definitions
      .extend(names.into_iter().map(|(name, _)| Definition {
        datum: datum.clone(),
        index: *index,
        name,
        transformers: self.transformers.clone(),
      }));
  }

  pub(crate) fn report(&mut self, error: CompileError) {
    let error = self.locate(error);

    let repeated = error.expansion.is_some()
      && self
        .errors
        .iter()
        .any(|known| known.kind == error.kind && known.span == error.span);

    if !repeated {
      self.errors.push(error);
    }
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

  fn statement(&mut self, datum: &Datum) -> Result<Expression> {
    let span = datum.span;

    let kind = match self.resolver.core(datum) {
      Some((form, items)) if form.placement() != Placement::Anywhere => {
        form.analyze(self, items, span)?
      }
      _ => return Ok(self.expression(datum)),
    };

    Ok(Expression { kind, span })
  }

  fn statements<'d>(
    data: Vec<Cow<'d, Datum>>,
    expansion: Option<&Rc<Expansion>>,
  ) -> Vec<Statement<'d>> {
    data
      .into_iter()
      .map(|datum| Statement {
        datum,
        expansion: expansion.cloned(),
      })
      .collect()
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

  fn transformer(&mut self, head: &Datum) -> Option<Rc<Transformer>> {
    match &head.kind {
      DatumKind::Path { fields, object } => {
        let ([field], DatumKind::Symbol(name)) =
          (fields.as_slice(), &object.kind)
        else {
          return None;
        };

        let Some(Reference::Binding(Binding::Module(module))) =
          self.resolver.lookup(name)
        else {
          return None;
        };

        let field = Name::from(field.as_str());

        let transformer = self
          .resolver
          .environment
          .namespace(&module)
          .filter(|namespace| namespace.exports.contains(&field))
          .and_then(|namespace| match namespace.bindings.get(&field)? {
            Binding::Macro(transformer) => Some(transformer.clone()),
            Binding::Global { .. }
            | Binding::Host
            | Binding::Module(_)
            | Binding::Structure(_) => None,
          })?;

        self.resolver.occurrence(name, object.span, false);

        self
          .resolver
          .member(&module, &field.text, object, head.span);

        Some(transformer)
      }
      DatumKind::Symbol(name) => {
        let Some(Reference::Binding(Binding::Macro(transformer))) =
          self.resolver.lookup(name)
        else {
          return None;
        };

        self.resolver.occurrence(name, head.span, false);

        Some(transformer)
      }
      _ => None,
    }
  }

  fn unfold<'d>(
    &mut self,
    statements: Vec<Statement<'d>>,
    level: &mut Level,
    defined: &mut BTreeSet<Name>,
  ) -> Vec<Statement<'d>> {
    let statements = self.flatten(statements, defined);

    if let Level::Top(declared) = level {
      for Statement { datum, expansion } in &statements {
        let result = self
          .expanding(expansion.clone(), |this| this.prepare(datum, declared));

        if let Err(error) = result {
          self.report(error);
        }

        if !self.tolerant && !self.failures.is_empty() {
          return Vec::new();
        }
      }
    }

    let mut unfolded = Vec::new();

    for statement in statements {
      if Self::is_shadowed(&statement.datum, defined) {
        unfolded.push(statement);
        continue;
      }

      let result = self.expanding(statement.expansion.clone(), |this| {
        this.expand(&statement.datum)
      });

      match result {
        Err(error) => self.report(error),
        Ok(None) => unfolded.push(statement),
        Ok(Some((expansion, datum))) => {
          let statements =
            Self::statements(vec![Cow::Owned(datum)], Some(&expansion));

          unfolded.extend(self.unfold(statements, level, defined));
        }
      }
    }

    unfolded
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

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn errors() {
    #[track_caller]
    fn case(source: &str, text: &str, message: &str) {
      let module = fy_syntax::parse("foo", source).unwrap();

      let script = Rc::new(Script {
        name: "foo".into(),
        origin: Origin::Main,
        text: source.into(),
      });

      let Err(Failure::Compile(errors)) = compile(
        &script,
        &module,
        Namespace::default(),
        &[],
        &mut TestEnvironment::default(),
      ) else {
        panic!("{source} compiled");
      };

      assert_eq!(
        errors
          .iter()
          .map(|error| (error.span.text(source), error.kind.to_string()))
          .collect::<Vec<(&str, String)>>(),
        [(text, message.replace('~', "`"))]
      );
    }

    case("(+ x 1)", "x", "~x~ is not defined");
    case(
      "(let (foobar 1) foobra)",
      "foobra",
      "~foobra~ is not defined, did you mean ~foobar~?",
    );
    case(
      "(struct Foo barbar) (fn ((Foo barbra: 1)) 1)",
      "barbra:",
      "~Foo~ has no field ~barbra~, did you mean ~barbar~?",
    );
    case(
      "app",
      "app",
      "~app~ is lent by the host, import it with ~(import host/app)~",
    );
    case("(if 1 2)", "(if 1 2)", "expected ~(if test then else)~");
    case("if", "if", "expected ~(if test then else)~");
    case(
      "(cond 1 => 2)",
      "1 => 2",
      "expected ~(cond test => result ... else => result)~",
    );
    case(
      "(let (x) 1)",
      "x",
      "expected ~(let (name value ...) body ...)~",
    );
    case("(define x 1) (define x 2)", "x", "~x~ is already defined");
    case("(fn (x [x]) 1)", "x", "~x~ is already defined");
    case(
      "(define Foo 1)",
      "Foo",
      "only structs can have capitalized names",
    );
    case("(struct foo)", "foo", "struct names must be capitalized");
    case("(struct Foo a a)", "a", "~a~ is already defined");
    case(
      "(struct Foo Bar)",
      "Bar",
      "only structs can have capitalized names",
    );
    case("(struct Foo _)", "_", "~_~ can't be used as a name");
    case(
      "(struct Foo a) (fn ((Foo a b)) 1)",
      "(Foo a b)",
      "~Foo~ has 1 field, found 2",
    );
    case(
      "(struct Foo a) (fn ((Foo b: 1)) 1)",
      "b:",
      "~Foo~ has no field ~b~",
    );
    case(
      "(struct Foo a) (fn (Foo) 1)",
      "Foo",
      "match its fields with ~(Foo ...)~",
    );
    case(
      "(fn () (struct Foo))",
      "(struct Foo)",
      "~struct~ can only be used at the top of a file",
    );
    case(
      "(+ 1 (define x 1))",
      "(define x 1)",
      "~define~ can only be used at the top of a file or body",
    );
    case(
      "(struct Foo a) (struct Foo a b)",
      "Foo",
      "~Foo~ is already defined",
    );
    case(
      "(macro (f))",
      "(macro (f))",
      "expected ~(macro (name pattern ...) body ...)~",
    );
    case(
      "(macro (F) 1)",
      "F",
      "only structs can have capitalized names",
    );
    case("(macro (else) 1)", "else", "~else~ can't be used as a name");
    case(
      "(macro f (g) => 1)",
      "(g) => 1",
      "expected ~(macro (name pattern ...) body ...)~",
    );
    case(
      "(macro (f) 1) (define (f) 1)",
      "f",
      "~f~ is already defined",
    );
    case("(macro (f a a) 1)", "a", "~a~ is already defined");
    case("(macro (f ...) 1)", "...", "~...~ can't be used here");
    case(
      "(macro (f a ... b ...) 1)",
      "...",
      "only one ~...~ is allowed here",
    );
    case(
      "(macro (f a ...) a)",
      "a",
      "~a~ can match several values, follow it with ~...~",
    );
    case("(macro (f a) [a ...])", "...", "~...~ can't be used here");
    case(
      "(macro (f a ...) [(a ...) ...])",
      "...",
      "~...~ can't be used here",
    );
    case("(macro (f) ,1)", ",1", "code can't run in a macro yet");
    case(
      "(macro (f) 1) f",
      "f",
      "~f~ is a macro and can't be used as a value",
    );
    case(
      "(fn () (macro (f) 1))",
      "(macro (f) 1)",
      "~macro~ can only be used at the top of a file",
    );
    case("(macro (f a) 1) (f)", "(f)", "expected ~(f a)~");
    case(
      "(macro f (f) => 1 (f [a]) => a) (f 1)",
      "(f 1)",
      "expected ~(f)~ or ~(f [a])~",
    );
    case("(macro (f) (f)) (f)", "(f)", "macros expand too deeply");
    case("(macro (f) (f) (f)) (f)", "(f)", "macros expand too deeply");
    case(
      "(macro (f) [(f) (f)]) (f)",
      "(f)",
      "macros expand too deeply",
    );
    case(
      "(macro (f a) (f [a])) (f 1)",
      "(f 1)",
      "macros expand too deeply",
    );
    case(
      "(macro (f a) (f (a a))) (f 1)",
      "(f 1)",
      "macros expand to too much code",
    );
    case(
      "(macro (f a ... & [b ...]) [[a b] ...]) (f 1 & [2 3])",
      "(f 1 & [2 3])",
      "values repeated together must have the same length",
    );
    case(
      "(fn ([a & b c]) 1)",
      "& b",
      "~&~ must come last in a pattern",
    );
    case(
      "(fn ((or a b)) 1)",
      "(or a b)",
      "patterns inside ~or~ must bind the same names",
    );
    case("(fn (a: b) 1)", "b", "~b~ is not defined");
    case(
      "(fn (a: 1 b) 1)",
      "b",
      "parameters go in order: names, ~& rest~, then labels",
    );
    case("(fn (else) 1)", "else", "~else~ can't be used as a name");
    case("(set! + 1)", "+", "~+~ can't be assigned");
    for (source, text) in [
      ("(fn (a: a) 1)", "a"),
      ("(fn (a: b b: 1) 1)", "b"),
      ("(fn (a: (fn () b) b: 1) 1)", "b"),
      ("(fn ((when a b) b) 1)", "b"),
      ("(struct Foo a: b b: 1)", "b"),
      ("(match [1] [(when a b) b] => 1)", "b"),
      ("(match 1 (or [a b] [(when a b) b]) => 1)", "b"),
      ("(let ([(when a b) b] 1) 1)", "b"),
      ("(for ([(when a b) b] []) 1)", "b"),
      ("(define [(when a b) b] 1)", "b"),
      ("(fn () (define [(when a b) b] 1) 1)", "b"),
    ] {
      case(
        source,
        text,
        &format!("~{text}~ is used before its definition"),
      );
    }
    for source in [
      "{a: 1 a: 2}",
      "'{a: 1 a: 2}",
      "`{a: 1 a: 2}",
      "(with 1 a: 1 a: 2)",
    ] {
      case(source, "a:", "this key is given more than once");
    }
    case("([1] 2)", "[1]", "lists and maps can't be called");
    case("`{a: ,@[1]}", ",@[1]", "~,@~ can't be used here");
    case("()", "()", "~()~ has nothing to call");
    case("(export x)", "x", "~x~ is not defined");
    case(
      "(import foo bar)",
      "bar",
      "expected ~(import path/name as: name only: [name ...])~",
    );
  }

  #[test]
  fn index() {
    #[track_caller]
    fn case(source: &str, expected: &[(&str, SymbolKind, &[usize])]) {
      let module = fy_syntax::parse("foo", source).unwrap();

      let index =
        analyze(&module, Origin::Main, &mut TestEnvironment::default()).index;

      assert_eq!(
        index
          .symbols
          .entries()
          .map(|(id, symbol)| {
            let spans = index
              .occurrences
              .iter()
              .filter(|occurrence| occurrence.referent == Referent::Symbol(id))
              .map(|occurrence| occurrence.span)
              .inspect(|span| assert_eq!(span.text(source), symbol.name))
              .map(|span| span.start)
              .collect::<Vec<usize>>();

            (symbol.name.as_str(), symbol.kind.clone(), spans)
          })
          .collect::<Vec<(&str, SymbolKind, Vec<usize>)>>(),
        expected
          .iter()
          .map(|(name, kind, spans)| (*name, kind.clone(), spans.to_vec()))
          .collect::<Vec<(&str, SymbolKind, Vec<usize>)>>(),
        "{source}"
      );
    }

    case(
      "(define (f x) (+ x bar)) (f 1)",
      &[
        ("f", SymbolKind::Function, &[26]),
        ("x", SymbolKind::Variable, &[11, 17]),
      ],
    );
    case(
      "(let (x 1) (let (x x) x))",
      &[
        ("x", SymbolKind::Variable, &[6, 19]),
        ("x", SymbolKind::Variable, &[17, 22]),
      ],
    );
    case(
      "(define [a] [1]) (set! a a)",
      &[("a", SymbolKind::Variable, &[9, 23, 25])],
    );
    case(
      "(struct Foo a) (Foo? Foo)",
      &[
        ("Foo", SymbolKind::Structure, &[16, 21]),
        ("a", SymbolKind::Field, &[12]),
      ],
    );
    case(
      "(import foo) foo.bar",
      &[("foo", SymbolKind::Module { path: "foo".into() }, &[13])],
    );
    case(
      "(define (f) 1) (macro (m a) (let (f f b (f a)) \"{f}{(a f:)}\"))",
      &[
        ("m", SymbolKind::Macro, &[]),
        ("f", SymbolKind::Function, &[36]),
      ],
    );
    case(
      "(fn (a b: 1) (a b:))",
      &[
        ("a", SymbolKind::Variable, &[5, 14]),
        ("b", SymbolKind::Label, &[16]),
      ],
    );
  }

  #[test]
  fn templates() {
    #[track_caller]
    fn case(template: &str, expected: &str) {
      let source =
        format!("(define f 1) (struct Foo x) (macro (m a b ...) {template})");

      let module = fy_syntax::parse("foo", &source).unwrap();

      let index =
        analyze(&module, Origin::Main, &mut TestEnvironment::default()).index;

      let start = source.find(template).unwrap();

      let marks = (start..start + template.len())
        .map(|offset| {
          if index
            .occurrences
            .iter()
            .any(|occurrence| occurrence.span.start == offset)
          {
            '^'
          } else {
            ' '
          }
        })
        .collect::<String>();

      assert_eq!(marks.trim_end(), expected, "{template}");
    }

    case("(f [f {x: f f:} & f] f.x)", " ^  ^     ^ ^     ^  ^");
    case("a b ... f", "        ^");
    case("(let (x f f f) f)", "        ^   ^");
    case("(let (a f b ...) f)", "        ^        ^");
    case("(let f (x f) f)", "");
    case("(let x (x f) f)", "          ^  ^");
    case("(for (x f) f)", "        ^  ^");
    case("(fn (x y: f) f)", "          ^  ^");
    case("(fn (f x: f) f)", "");
    case("(match f f => f _ => f)", "       ^             ^");
    case(
      "(match f (when (Foo x) (= x f)) => f)",
      "       ^        ^           ^      ^",
    );
    case(
      "(try f (catch (or f [f]) => f x => f) (finally f))",
      "     ^                             ^           ^",
    );
    case("(define (x f) f) (x f)", "                    ^");
    case("(when f (define f 1) f)", "      ^");
    case("(define f 1) f", "");
    case("'f `(f ,f ,@f) (quote f)", "        ^   ^");
    case("\"f{f}\"", "   ^");
    case("(: f f) (. f f)", "     ^     ^");
    case(
      "(macro (x f) f) (macro (x) f)",
      "                           ^",
    );
    case("(struct Bar f y: f)", "                 ^");
  }

  #[test]
  fn recovery() {
    let module = fy_syntax::parse("foo", "(fn (x) (+ a (if x)) x b)").unwrap();

    assert_eq!(
      analyze(&module, Origin::Main, &mut TestEnvironment::default())
        .errors
        .into_iter()
        .map(|error| error.kind.to_string())
        .collect::<Vec<String>>(),
      [
        "`a` is not defined",
        "expected `(if test then else)`",
        "`b` is not defined",
      ]
    );
  }
}
