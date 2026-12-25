use super::*;

pub(crate) struct BeginForm;

impl Form for BeginForm {
  const NAME: &'static str = "begin";
  const USAGE: &'static str = "(begin body ...)";

  fn analyze<E: Environment>(
    analyzer: &mut Analyzer<'_, E>,
    items: &[Datum],
    span: Span,
  ) -> Result<ExpressionKind> {
    Ok(analyzer.body(items, span)?.kind)
  }
}
