use super::*;

pub(crate) struct LetForm;

impl LetForm {
  fn bindings<E: Environment>(
    lowerer: &mut Lowerer<'_, E>,
    bindings: &[Datum],
    body: &[Datum],
    span: Span,
  ) -> Result<ExpressionKind> {
    lowerer.isolate(lowerer.scope, |this| {
      let bindings = bindings
        .chunks(2)
        .map(|binding| {
          let [name, value] = binding else {
            return Self::malformed(binding[0].span);
          };

          let value = this.expression(value);

          let variables = this.variables(iter::once(name), false)?;

          this.resolver.scopes.push(variables);

          Ok((PatternLowerer::new(this).pattern(name)?, value))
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
    lowerer: &mut Lowerer<'_, E>,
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

      arguments.push(lowerer.expression(value));
    }

    let variables = lowerer.resolver.create(
      vec![(name.clone(), name_span)],
      true,
      lowerer.scope,
    )?;

    let variable = variables[name].clone();

    if let Some(symbol) = variable.symbol.get() {
      lowerer.resolver.index.symbols[symbol].kind = SymbolKind::Function;
    }

    let lambda = lowerer.scoped(variables, |this| {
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

  fn lower<E: Environment>(
    lowerer: &mut Lowerer<'_, E>,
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
      ] => Self::bindings(lowerer, bindings, body, span),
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
      ] => Self::named(lowerer, (name, *name_span), bindings, body, span),
      _ => Self::malformed(span),
    }
  }
}
