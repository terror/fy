use super::*;

pub(crate) struct FnForm;

impl FnForm {
  pub(crate) fn lambda<E: Environment>(
    analyzer: &mut Analyzer<'_, E>,
    name: &str,
    parameters: &[Datum],
    body: &[Datum],
    span: Span,
  ) -> Result<Lambda> {
    analyzer.isolate(analyzer.scope, |this| {
      this.resolver.functions.push(Vec::new());

      let mut names = Names::new();

      for datum in parameters {
        match &datum.kind {
          DatumKind::Pair {
            key: Key::Symbol(name),
            label,
            ..
          } => names.push((name.clone(), *label)),
          _ => pattern_names(datum, &mut names)?,
        }
      }

      let variables = this.resolver.create(names, false, this.scope)?;

      this.resolver.scopes.push(variables);

      let mut positional = Vec::new();

      let mut rest = None;

      let mut labels = Vec::new();

      for datum in parameters {
        match &datum.kind {
          DatumKind::Pair {
            key: Key::Symbol(name),
            value,
            ..
          } => {
            let default = value.as_deref().map(|value| this.expression(value));

            let variable = this.resolver.scopes.last()[name].clone();

            variable.defined.set(true);

            if let Some(symbol) = variable.symbol.get() {
              this.resolver.index.symbols[symbol].kind = SymbolKind::Label;
            }

            labels.push(LabelParameter {
              default,
              name: this.resolver.environment.intern(&name.text),
              variable,
            });
          }
          DatumKind::Spread(datum) if rest.is_none() && labels.is_empty() => {
            rest = Some(PatternAnalyzer::new(this).pattern(datum)?);
          }
          _ if rest.is_none() && labels.is_empty() => {
            positional.push(PatternAnalyzer::new(this).pattern(datum)?);
          }
          _ => {
            return Err(CompileError::new(
              CompileErrorKind::ParameterOrder,
              datum.span,
            ));
          }
        }
      }

      let body = this.body(body, span)?;

      Ok(Lambda {
        body: body.into(),
        captures: this.resolver.functions.pop().unwrap(),
        labels,
        name: name.into(),
        names: Vec::new(),
        positional,
        rest,
      })
    })
  }
}

impl Form for FnForm {
  const NAME: &'static str = "fn";
  const USAGE: &'static str = "(fn (parameter ...) body ...)";

  fn analyze<E: Environment>(
    analyzer: &mut Analyzer<'_, E>,
    items: &[Datum],
    span: Span,
  ) -> Result<ExpressionKind> {
    match items {
      [
        Datum {
          kind: DatumKind::Form(parameters),
          ..
        },
        body @ ..,
      ] => Ok(ExpressionKind::Lambda(Self::lambda(
        analyzer, "", parameters, body, span,
      )?)),
      _ => Self::malformed(span),
    }
  }
}
