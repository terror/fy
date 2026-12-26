use super::*;

pub(crate) struct WhileForm;

impl Form for WhileForm {
  const NAME: &'static str = "while";
  const USAGE: &'static str = "(while test body ...)";

  fn lower<E: Environment>(
    lowerer: &mut Lowerer<'_, E>,
    items: &[Datum],
    span: Span,
  ) -> Result<ExpressionKind> {
    let (test, body) = lowerer.tested(Self::USAGE, items, span)?;

    Ok(ExpressionKind::While {
      body: body.into(),
      test: test.into(),
    })
  }
}
