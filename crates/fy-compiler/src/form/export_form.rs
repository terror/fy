use super::*;

pub(crate) struct ExportForm;

impl Form for ExportForm {
  const NAME: &'static str = "export";
  const PLACEMENT: Placement = Placement::Top;
  const USAGE: &'static str = "(export name ...)";

  fn lower<E: Environment>(
    lowerer: &mut Lowerer<'_, E>,
    items: &[Datum],
    _span: Span,
  ) -> Result<ExpressionKind> {
    for datum in items {
      let DatumKind::Symbol(name) = &datum.kind else {
        return Self::malformed(datum.span);
      };

      let Some(binding) = lowerer.resolver.namespace.bindings.get(name) else {
        return Err(CompileError::new(
          lowerer.resolver.undefined(name, datum.span),
          datum.span,
        ));
      };

      let predicate = matches!(binding, Binding::Structure(_))
        .then(|| name.append("?"))
        .filter(|name| lowerer.resolver.namespace.bindings.contains_key(name));

      lowerer.resolver.occurrence(name, datum.span, false);

      lowerer.resolver.namespace.exports.insert(name.clone());
      lowerer.resolver.namespace.exports.extend(predicate);
    }

    Ok(ExpressionKind::Constant(Literal::Nil))
  }
}
