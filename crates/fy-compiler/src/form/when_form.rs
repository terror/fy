use super::*;

pub(crate) struct WhenForm;

impl Form for WhenForm {
  const NAME: &'static str = "when";
  const USAGE: &'static str = "(when test body ...)";

  fn lower<E: Environment>(
    lowerer: &mut Lowerer<'_, E>,
    items: &[Datum],
    span: Span,
  ) -> Result<ExpressionKind> {
    let (test, body) = lowerer.tested(Self::USAGE, items, span)?;

    Ok(ExpressionKind::If {
      otherwise: Expression::nil(span).into(),
      test: test.into(),
      then: body.into(),
    })
  }
}
