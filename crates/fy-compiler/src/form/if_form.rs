use super::*;

pub(crate) struct IfForm;

impl Form for IfForm {
  const NAME: &'static str = "if";
  const USAGE: &'static str = "(if test then else)";

  fn lower<E: Environment>(
    lowerer: &mut Lowerer<'_, E>,
    items: &[Datum],
    span: Span,
  ) -> Result<ExpressionKind> {
    let [test, then, otherwise] = items else {
      return Self::malformed(span);
    };

    Ok(ExpressionKind::If {
      test: lowerer.expression(test).into(),
      then: lowerer.expression(then).into(),
      otherwise: lowerer.expression(otherwise).into(),
    })
  }
}
