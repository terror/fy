use super::*;

pub(crate) struct WhileForm;

impl Form for WhileForm {
  const NAME: &'static str = "while";
  const USAGE: &'static str = "(while test body ...)";

  fn analyze<E: Environment>(
    analyzer: &mut Analyzer<'_, E>,
    items: &[Datum],
    span: Span,
  ) -> Result<ExpressionKind> {
    let (test, body) = analyzer.tested(Self::USAGE, items, span)?;

    Ok(ExpressionKind::While {
      body: body.into(),
      test: test.into(),
    })
  }
}
