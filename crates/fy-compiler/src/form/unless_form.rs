use super::*;

pub(crate) struct UnlessForm;

impl Form for UnlessForm {
  const NAME: &'static str = "unless";
  const USAGE: &'static str = "(unless test body ...)";

  fn lower<E: Environment>(
    lowerer: &mut Lowerer<'_, E>,
    items: &[Datum],
    span: Span,
  ) -> Result<ExpressionKind> {
    let (test, body) = lowerer.tested(Self::USAGE, items, span)?;

    Ok(ExpressionKind::If {
      otherwise: body.into(),
      test: test.into(),
      then: Expression::nil(span).into(),
    })
  }
}
