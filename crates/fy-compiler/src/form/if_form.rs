use super::*;

pub(crate) struct IfForm;

impl Form for IfForm {
  const NAME: &'static str = "if";
  const USAGE: &'static str = "(if test then else)";

  fn analyze<E: Environment>(
    analyzer: &mut Analyzer<'_, E>,
    items: &[Datum],
    span: Span,
  ) -> Result<ExpressionKind> {
    let [test, then, otherwise] = items else {
      return Self::malformed(span);
    };

    Ok(ExpressionKind::If {
      test: analyzer.expression(test).into(),
      then: analyzer.expression(then).into(),
      otherwise: analyzer.expression(otherwise).into(),
    })
  }
}
