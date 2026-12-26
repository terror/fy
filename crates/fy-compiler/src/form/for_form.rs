use super::*;

pub(crate) struct ForForm;

impl ForForm {
  fn bindings<E: Environment>(
    lowerer: &mut Lowerer<'_, E>,
    bindings: &[Datum],
    body: &[Datum],
    span: Span,
  ) -> Result<ExpressionKind> {
    let [name, list, bindings @ ..] = bindings else {
      return Self::malformed(span);
    };

    let list = lowerer.expression(list);

    let variables = lowerer.variables(iter::once(name), false)?;

    let (pattern, body) = lowerer.scoped(variables, |this| {
      let pattern = PatternLowerer::new(this).pattern(name)?;

      let body = if bindings.is_empty() {
        this.body(body, span)?
      } else {
        Expression {
          kind: Self::bindings(this, bindings, body, span)?,
          span,
        }
      };

      Ok((pattern, body))
    })?;

    Ok(ExpressionKind::For {
      body: body.into(),
      list: list.into(),
      pattern,
    })
  }
}

impl Form for ForForm {
  const NAME: &'static str = "for";
  const USAGE: &'static str = "(for (name list ...) body ...)";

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
      ] if !bindings.is_empty() => {
        Self::bindings(lowerer, bindings, body, span)
      }
      _ => Self::malformed(span),
    }
  }
}
