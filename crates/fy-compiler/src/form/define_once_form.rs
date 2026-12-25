use super::*;

pub(crate) struct DefineOnceForm;

impl Form for DefineOnceForm {
  const NAME: &'static str = "define-once";
  const PLACEMENT: Placement = Placement::Top;
  const USAGE: &'static str = "(define-once name value)";

  fn analyze<E: Environment>(
    analyzer: &mut Analyzer<'_, E>,
    items: &[Datum],
    span: Span,
  ) -> Result<ExpressionKind> {
    DefineForm::define(analyzer, items, true, span)
  }

  fn declare<E: Environment>(
    analyzer: &mut Analyzer<'_, E>,
    items: &[Datum],
    span: Span,
    declared: &mut BTreeSet<Name>,
  ) -> Result {
    DefineForm::declare(analyzer, items, span, declared)
  }
}
