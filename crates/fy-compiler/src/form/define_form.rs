use super::*;

pub(crate) struct DefineForm;

impl DefineForm {
  pub(crate) fn define<E: Environment>(
    analyzer: &mut Analyzer<'_, E>,
    items: &[Datum],
    once: bool,
    span: Span,
  ) -> Result<ExpressionKind> {
    let (target, value) = Self::definition(analyzer, items, span)?;

    let names = target_names(target)?;

    let globals = names
      .iter()
      .map(|(name, _)| {
        match analyzer.resolver.namespace.bindings.get(name)? {
          Binding::Global { index, .. } => Some(*index),
          Binding::Host
          | Binding::Macro(_)
          | Binding::Module(_)
          | Binding::Structure(_) => None,
        }
      })
      .collect::<Option<Vec<GlobalId>>>();

    let Some(globals) = globals else {
      return Ok(ExpressionKind::Constant(Literal::Nil));
    };

    analyzer.defined.extend(&globals);

    for (name, _) in &names {
      analyzer.pending.remove(name);
    }

    if matches!(target.kind, DatumKind::Symbol(_)) || is_function(target) {
      return Ok(ExpressionKind::Define {
        index: globals[0],
        once,
        value: value.into(),
      });
    }

    if once {
      return DefineOnceForm::malformed(span);
    }

    let symbols = analyzer.resolver.index.symbols.next();

    let variables =
      analyzer
        .resolver
        .create(names.clone(), false, analyzer.scope)?;

    analyzer.resolver.index.symbols.truncate(symbols);

    for (name, variable) in &variables {
      variable
        .symbol
        .set(analyzer.resolver.globals.get(name).copied());
    }

    let pattern = analyzer.scoped(variables.clone(), |this| {
      PatternAnalyzer::new(this).pattern(target)
    })?;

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

  fn definition<'d, E: Environment>(
    analyzer: &mut Analyzer<'_, E>,
    items: &'d [Datum],
    span: Span,
  ) -> Result<(&'d Datum, Expression)> {
    let Some((target, rest)) = items.split_first() else {
      return Self::malformed(span);
    };

    if let DatumKind::Form(head) = &target.kind
      && is_function(target)
    {
      let DatumKind::Symbol(name) = &head[0].kind else {
        unreachable!("functions are named by symbols");
      };

      let lambda =
        FnForm::lambda(analyzer, &name.text, &head[1..], rest, span)?;

      return Ok((
        target,
        Expression {
          kind: ExpressionKind::Lambda(lambda),
          span,
        },
      ));
    }

    let [value] = rest else {
      return Self::malformed(span);
    };

    let mut value = analyzer.expression(value);

    if let (DatumKind::Symbol(name), ExpressionKind::Lambda(lambda)) =
      (&target.kind, &mut value.kind)
    {
      lambda.name.clone_from(&name.text);
    }

    Ok((target, value))
  }

  pub(crate) fn local<E: Environment>(
    analyzer: &mut Analyzer<'_, E>,
    items: &[Datum],
    span: Span,
  ) -> Result<Expression> {
    let (target, value) =
      analyzer.isolate(span, |this| Self::definition(this, items, span))?;

    let pattern = if is_function(target) {
      PatternAnalyzer::new(analyzer).variable(&target_names(target)?[0].0)
    } else {
      PatternAnalyzer::new(analyzer).pattern(target)?
    };

    Ok(Expression {
      kind: ExpressionKind::Bind {
        pattern,
        value: value.into(),
      },
      span,
    })
  }
}

impl Form for DefineForm {
  const NAME: &'static str = "define";
  const PLACEMENT: Placement = Placement::Body;
  const USAGE: &'static str =
    "(define name value)` or `(define (name parameter ...) body ...)";

  fn analyze<E: Environment>(
    analyzer: &mut Analyzer<'_, E>,
    items: &[Datum],
    span: Span,
  ) -> Result<ExpressionKind> {
    Self::define(analyzer, items, false, span)
  }

  fn declare<E: Environment>(
    analyzer: &mut Analyzer<'_, E>,
    items: &[Datum],
    _span: Span,
    declared: &mut BTreeSet<Name>,
  ) -> Result {
    let Some((target, _)) = items.split_first() else {
      return Ok(());
    };

    let names = target_names(target)?;

    let signature = items
      .first()
      .filter(|target| is_function(target))
      .map(|target| target.span);

    for (name, span) in names {
      claim(declared, &name, span)?;

      analyzer.resolver.symbol_global(
        &name,
        span,
        if signature.is_some() {
          SymbolKind::Function
        } else {
          SymbolKind::Variable
        },
        signature,
      );

      analyzer.declare_global(name);
    }

    Ok(())
  }
}
