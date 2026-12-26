use super::*;

pub(crate) struct OrForm;

impl Form for OrForm {
  const NAME: &'static str = "or";
  const USAGE: &'static str = "(or value ...)";

  fn lower<E: Environment>(
    lowerer: &mut Lowerer<'_, E>,
    items: &[Datum],
    _span: Span,
  ) -> Result<ExpressionKind> {
    Ok(ExpressionKind::Or(lowerer.expressions(items)))
  }
}
