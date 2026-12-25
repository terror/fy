use super::*;

pub(crate) struct LetForm;

impl LetForm {
  fn bindings<E: Environment>(
    analyzer: &mut Analyzer<'_, E>,
    bindings: &[Datum],
    body: &[Datum],
    span: Span,
  ) -> Result<ExpressionKind> {
    analyzer.isolate(analyzer.scope, |this| {
      let bindings = bindings
        .chunks(2)
        .map(|binding| {
          let [name, value] = binding else {
            return Self::malformed(binding[0].span);
          };

          let value = this.expression(value);

          let variables = this.variables(iter::once(name), false)?;

          this.resolver.scopes.push(variables);

          Ok((PatternAnalyzer::new(this).pattern(name)?, value))
        })
        .collect::<Result<Vec<(Pattern, Expression)>>>()?;

      let body = this.body(body, span)?;

      Ok(ExpressionKind::Let {
        bindings,
        body: body.into(),
      })
    })
  }

  fn named<E: Environment>(
    analyzer: &mut Analyzer<'_, E>,
    (name, name_span): (&Name, Span),
    bindings: &[Datum],
    body: &[Datum],
    span: Span,
  ) -> Result<ExpressionKind> {
    let mut parameters = Vec::new();

    let mut arguments = Vec::new();

    for binding in bindings.chunks(2) {
      let [name, value] = binding else {
        return Self::malformed(binding[0].span);
      };

      parameters.push(name.clone());

      arguments.push(analyzer.expression(value));
    }

    let variables = analyzer.resolver.create(
      vec![(name.clone(), name_span)],
      true,
      analyzer.scope,
    )?;

    let variable = variables[name].clone();

    if let Some(symbol) = variable.symbol.get() {
      analyzer.resolver.index.symbols[symbol].kind = SymbolKind::Function;
    }

    let lambda = analyzer.scoped(variables, |this| {
      FnForm::lambda(this, &name.text, &parameters, body, span)
    })?;

    Ok(ExpressionKind::Loop(NamedLoop::new(
      arguments, lambda, variable,
    )))
  }
}

impl Form for LetForm {
  const NAME: &'static str = "let";
  const USAGE: &'static str = "(let (name value ...) body ...)";

  fn analyze<E: Environment>(
    analyzer: &mut Analyzer<'_, E>,
    items: &[Datum],
    span: Span,
  ) -> Result<ExpressionKind> {
    match items {
      [
        Datum {
          kind: DatumKind::Form(bindings),
          ..
        },
        body @ ..,
      ] => Self::bindings(analyzer, bindings, body, span),
      [
        Datum {
          kind: DatumKind::Symbol(name),
          span: name_span,
        },
        Datum {
          kind: DatumKind::Form(bindings),
          ..
        },
        body @ ..,
      ] => Self::named(analyzer, (name, *name_span), bindings, body, span),
      _ => Self::malformed(span),
    }
  }
}
