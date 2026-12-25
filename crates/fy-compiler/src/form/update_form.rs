use super::*;

pub(crate) struct UpdateForm;

impl Form for UpdateForm {
  const NAME: &'static str = "update!";
  const USAGE: &'static str = "(update! name function argument ...)";

  fn analyze<E: Environment>(
    analyzer: &mut Analyzer<'_, E>,
    items: &[Datum],
    span: Span,
  ) -> Result<ExpressionKind> {
    let [target, function, arguments @ ..] = items else {
      return Self::malformed(span);
    };

    if let DatumKind::Path { object, .. } = &target.kind
      && !matches!(object.kind, DatumKind::Symbol(_))
    {
      return Self::malformed(target.span);
    }

    let value = Datum {
      kind: DatumKind::Form(
        [function, target]
          .into_iter()
          .chain(arguments)
          .cloned()
          .collect(),
      ),
      span,
    };

    let value = analyzer.expression(&value);

    SetForm::assign(analyzer, target, value, Self::USAGE)
  }
}
