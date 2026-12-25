use super::*;

pub(crate) struct WithForm;

impl Form for WithForm {
  const NAME: &'static str = "with";
  const USAGE: &'static str = "(with value field: value ...)";

  fn analyze<E: Environment>(
    analyzer: &mut Analyzer<'_, E>,
    items: &[Datum],
    span: Span,
  ) -> Result<ExpressionKind> {
    let Some((object, entries)) = items.split_first() else {
      return Self::malformed(span);
    };

    Ok(ExpressionKind::With {
      object: analyzer.expression(object).into(),
      entries: analyzer
        .entries(entries, CompileErrorKind::Malformed { usage: Self::USAGE })?,
    })
  }
}
