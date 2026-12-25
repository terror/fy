use super::*;

pub(crate) struct QuoteForm;

impl Form for QuoteForm {
  const NAME: &'static str = "quote";
  const USAGE: &'static str = "(quote value)";

  fn analyze<E: Environment>(
    analyzer: &mut Analyzer<'_, E>,
    items: &[Datum],
    span: Span,
  ) -> Result<ExpressionKind> {
    let [datum] = items else {
      return Self::malformed(span);
    };

    Ok(ExpressionKind::Constant(
      Quoter::new(analyzer).quote(datum)?,
    ))
  }
}
