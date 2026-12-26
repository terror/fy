use super::*;

pub(crate) struct DefineOnceForm;

impl Form for DefineOnceForm {
  const NAME: &'static str = "define-once";
  const PLACEMENT: Placement = Placement::Top;
  const USAGE: &'static str = "(define-once name value)";

  fn declare<E: Environment>(
    lowerer: &mut Lowerer<'_, E>,
    items: &[Datum],
    span: Span,
    declared: &mut BTreeSet<Name>,
  ) -> Result {
    DefineForm::declare(lowerer, items, span, declared)
  }

  fn lower<E: Environment>(
    lowerer: &mut Lowerer<'_, E>,
    items: &[Datum],
    span: Span,
  ) -> Result<ExpressionKind> {
    DefineForm::define(lowerer, items, true, span)
  }
}
