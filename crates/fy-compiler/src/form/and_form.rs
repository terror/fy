use super::*;

pub(crate) struct AndForm;

impl Form for AndForm {
  const NAME: &'static str = "and";
  const USAGE: &'static str = "(and value ...)";

  fn analyze<E: Environment>(
    analyzer: &mut Analyzer<'_, E>,
    items: &[Datum],
    _span: Span,
  ) -> Result<ExpressionKind> {
    Ok(ExpressionKind::And(analyzer.expressions(items)))
  }
}
