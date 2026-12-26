use super::*;

pub(crate) struct BeginForm;

impl Form for BeginForm {
  const NAME: &'static str = "begin";
  const USAGE: &'static str = "(begin body ...)";

  fn lower<E: Environment>(
    lowerer: &mut Lowerer<'_, E>,
    items: &[Datum],
    span: Span,
  ) -> Result<ExpressionKind> {
    Ok(lowerer.body(items, span)?.kind)
  }
}
