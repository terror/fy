use super::*;

pub(crate) struct AndForm;

impl Form for AndForm {
  const NAME: &'static str = "and";
  const USAGE: &'static str = "(and value ...)";

  fn lower<E: Environment>(
    lowerer: &mut Lowerer<'_, E>,
    items: &[Datum],
    _span: Span,
  ) -> Result<ExpressionKind> {
    Ok(ExpressionKind::And(lowerer.expressions(items)))
  }
}
