use super::*;

impl<E: Environment> Analyzer<'_, E> {
  pub(super) fn claim(
    declared: &mut BTreeSet<Name>,
    name: &Name,
    span: Span,
  ) -> Result {
    if declared.insert(name.clone()) {
      Ok(())
    } else {
      Self::fail(
        CompileErrorKind::Duplicate {
          name: name.to_string(),
        },
        span,
      )
    }
  }

  pub(super) fn declare(
    &mut self,
    datum: &Datum,
    declared: &mut BTreeSet<Name>,
  ) -> Result {
    let Some((form, items)) = self.resolver.core(datum) else {
      return Ok(());
    };

    let names = match (form, items) {
      (CoreForm::Define | CoreForm::DefineOnce, [target, ..]) => {
        target_names(target)?
      }
      (CoreForm::Struct, items) => {
        vec![self.declare_structure(items, datum.span, declared)?]
      }
      _ => return Ok(()),
    };

    let signature = items
      .first()
      .filter(|target| is_function(target))
      .map(|target| target.span);

    for (name, span) in names {
      Self::claim(declared, &name, span)?;

      if form != CoreForm::Struct {
        self.resolver.symbol_global(
          &name,
          span,
          if signature.is_some() {
            SymbolKind::Function
          } else {
            SymbolKind::Variable
          },
          signature,
        );
      }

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

    Ok(())
  }

  pub(super) fn define(
    &mut self,
    items: &[Datum],
    once: bool,
    span: Span,
  ) -> Result<ExpressionKind> {
    let (target, value) = self.definition(items, span)?;

    let names = target_names(target)?;

    let globals = names
      .iter()
      .map(
        |(name, _)| match self.resolver.namespace.bindings.get(name)? {
          Binding::Global { index, .. } => Some(*index),
          Binding::Host
          | Binding::Macro(_)
          | Binding::Module(_)
          | Binding::Structure(_) => None,
        },
      )
      .collect::<Option<Vec<GlobalId>>>();

    let Some(globals) = globals else {
      return Ok(ExpressionKind::Constant(Literal::Nil));
    };

    self.defined.extend(&globals);

    for (name, _) in &names {
      self.pending.remove(name);
    }

    if matches!(target.kind, DatumKind::Symbol(_)) || is_function(target) {
      return Ok(ExpressionKind::Define {
        index: globals[0],
        once,
        value: value.into(),
      });
    }

    if once {
      return Self::malformed(CoreForm::DefineOnce, span);
    }

    let symbols = self.resolver.index.symbols.next();

    let variables = self.resolver.create(names.clone(), false, self.scope)?;

    self.resolver.index.symbols.truncate(symbols);

    for (name, variable) in &variables {
      variable
        .symbol
        .set(self.resolver.globals.get(name).copied());
    }

    let pattern =
      self.scoped(variables.clone(), |this| this.pattern(target))?;

    let expressions = names
      .iter()
      .zip(globals)
      .map(|((name, span), index)| Expression {
        kind: ExpressionKind::Define {
          index,
          once: false,
          value: Expression {
            kind: ExpressionKind::Variable(variables[name].clone()),
            span: *span,
          }
          .into(),
        },
        span: *span,
      })
      .collect::<Vec<Expression>>();

    Ok(ExpressionKind::Let {
      bindings: vec![(pattern, value)],
      body: Expression {
        kind: ExpressionKind::Block {
          expressions,
          variables: Vec::new(),
        },
        span,
      }
      .into(),
    })
  }

  pub(super) fn definition<'d>(
    &mut self,
    items: &'d [Datum],
    span: Span,
  ) -> Result<(&'d Datum, Expression)> {
    let Some((target, rest)) = items.split_first() else {
      return Self::malformed(CoreForm::Define, span);
    };

    if let DatumKind::Form(head) = &target.kind
      && is_function(target)
    {
      let DatumKind::Symbol(name) = &head[0].kind else {
        unreachable!("functions are named by symbols");
      };

      let lambda = self.lambda(&name.text, &head[1..], rest, span)?;

      return Ok((
        target,
        Expression {
          kind: ExpressionKind::Lambda(lambda),
          span,
        },
      ));
    }

    let [value] = rest else {
      return Self::malformed(CoreForm::Define, span);
    };

    let mut value = self.expression(value);

    if let (DatumKind::Symbol(name), ExpressionKind::Lambda(lambda)) =
      (&target.kind, &mut value.kind)
    {
      lambda.name.clone_from(&name.text);
    }

    Ok((target, value))
  }

  pub(super) fn record(&mut self, datum: &Datum, expression: &Expression) {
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
}
