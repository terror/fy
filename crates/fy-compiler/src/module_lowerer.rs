use super::*;

pub(crate) struct ModuleLowerer<'a, E: Environment> {
  definitions: Vec<Definition>,
  lowerer: Lowerer<'a, E>,
}

impl<'a, E: Environment> ModuleLowerer<'a, E> {
  fn declare(
    lowerer: &mut Lowerer<'_, E>,
    datum: &Datum,
    declared: &mut BTreeSet<Name>,
  ) -> Result {
    if let Some((form, items)) = lowerer.resolver.core(datum) {
      form.declare(lowerer, items, datum.span, declared)?;
    }

    Ok(())
  }

  fn expressions(&mut self, statements: &[Statement]) -> Vec<Expression> {
    let mut expressions = Vec::new();

    for Statement { datum, expansion } in statements {
      self.lowerer.expander.transformers.clear();

      let result = self.lowerer.expanding(expansion.clone(), |lowerer| {
        lowerer.isolate(datum.span, |lowerer| Self::statement(lowerer, datum))
      });

      match result {
        Ok(expression) => {
          self.record(datum, &expression);
          expressions.push(expression);
        }
        Err(error) => self.lowerer.report(error),
      }
    }

    expressions
  }

  fn finish(
    mut self,
    expressions: Vec<Expression>,
    positional: Vec<Pattern>,
  ) -> (Lambda, Analysis<E::Error>) {
    let errors = self.lowerer.reporter.finish();

    self
      .lowerer
      .resolver
      .index
      .occurrences
      .sort_by_key(|occurrence| (occurrence.span.start, occurrence.span.end));

    self.lowerer.resolver.index.occurrences.dedup();

    for name in &self.lowerer.resolver.namespace.exports {
      if let Some(symbol) = self.lowerer.resolver.globals.get(name) {
        self.lowerer.resolver.index.symbols[*symbol].exported = true;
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
        defined: self.lowerer.defined,
        definitions: self.definitions,
        errors,
        failures: self.lowerer.failures,
        index: self.lowerer.resolver.index,
        namespace: self.lowerer.resolver.namespace,
        warnings: Vec::new(),
      },
    )
  }

  fn locals(&mut self, names: &[String]) -> Vec<Pattern> {
    let function = self.lowerer.resolver.functions.len() - 1;

    let variables = names
      .iter()
      .map(|name| {
        let variable = Variable::new(
          self.lowerer.resolver.environment.intern(name),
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

    self
      .lowerer
      .resolver
      .scopes
      .push(variables.into_iter().collect());

    patterns
  }

  pub(crate) fn lower(
    mut self,
    module: &Module,
    locals: &[String],
  ) -> (Lambda, Analysis<E::Error>) {
    self.lowerer.resolver.functions.push(Vec::new());

    let positional = self.locals(locals);

    let statements = self.statements(module);

    let expressions = self.expressions(&statements);

    self.finish(expressions, positional)
  }

  pub(crate) fn new(
    environment: &'a mut E,
    namespace: Namespace,
    origin: Origin,
    tolerant: bool,
  ) -> Self {
    Self {
      definitions: Vec::new(),
      lowerer: Lowerer::new(environment, namespace, origin, tolerant),
    }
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

    if self.lowerer.expander.transformers.is_empty()
      || !matches!(
        &value.kind,
        ExpressionKind::Lambda(lambda) if lambda.captures.is_empty()
      )
    {
      return;
    }

    let Some((_, [target, ..])) = self.lowerer.resolver.core(datum) else {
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
        transformers: self.lowerer.expander.transformers.clone(),
      }));
  }

  fn statement(
    lowerer: &mut Lowerer<'_, E>,
    datum: &Datum,
  ) -> Result<Expression> {
    let span = datum.span;

    let kind = match lowerer.resolver.core(datum) {
      Some((form, items)) if form.placement() != Placement::Anywhere => {
        form.lower(lowerer, items, span)?
      }
      _ => return Ok(lowerer.expression(datum)),
    };

    Ok(Expression { kind, span })
  }

  fn statements<'d>(&mut self, module: &'d Module) -> Vec<Statement<'d>> {
    let mut unfolder =
      Unfolder::new(&mut self.lowerer, Level::Top(BTreeSet::new()));

    let mut statements = unfolder.unfold(Statement::sequence(
      module.data.iter().map(Cow::Borrowed).collect(),
      None,
    ));

    let level = unfolder.into_level();

    if !self.lowerer.tolerant && !self.lowerer.failures.is_empty() {
      return Vec::new();
    }

    if let Level::Top(mut declared) = level {
      statements.retain(|Statement { datum, expansion }| {
        let result = self.lowerer.expanding(expansion.clone(), |lowerer| {
          Self::declare(lowerer, datum, &mut declared)
        });

        let Err(error) = result else {
          return true;
        };

        self.lowerer.report(error);

        !matches!(
          self.lowerer.resolver.core(datum),
          Some((CoreForm::Struct, _))
        )
      });
    }

    statements
  }
}
