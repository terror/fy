use super::*;

pub(crate) struct ExportForm;

impl Form for ExportForm {
  const NAME: &'static str = "export";
  const PLACEMENT: Placement = Placement::Top;
  const USAGE: &'static str = "(export name ...)";

  fn analyze<E: Environment>(
    analyzer: &mut Analyzer<'_, E>,
    items: &[Datum],
    _span: Span,
  ) -> Result<ExpressionKind> {
    for datum in items {
      let DatumKind::Symbol(name) = &datum.kind else {
        return Self::malformed(datum.span);
      };

      let Some(binding) = analyzer.resolver.namespace.bindings.get(name) else {
        return Err(CompileError::new(
          analyzer.resolver.undefined(name),
          datum.span,
        ));
      };

      let predicate = matches!(binding, Binding::Structure(_))
        .then(|| name.append("?"))
        .filter(|name| analyzer.resolver.namespace.bindings.contains_key(name));

      analyzer.resolver.occurrence(name, datum.span, false);

      analyzer.resolver.namespace.exports.insert(name.clone());
      analyzer.resolver.namespace.exports.extend(predicate);
    }

    Ok(ExpressionKind::Constant(Literal::Nil))
  }
}
