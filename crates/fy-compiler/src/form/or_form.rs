use super::*;

pub(crate) struct OrForm;

impl Form for OrForm {
  const NAME: &'static str = "or";
  const USAGE: &'static str = "(or value ...)";

  fn analyze<E: Environment>(
    analyzer: &mut Analyzer<'_, E>,
    items: &[Datum],
    _span: Span,
  ) -> Result<ExpressionKind> {
    Ok(ExpressionKind::Or(analyzer.expressions(items)))
  }
}
