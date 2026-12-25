use super::*;

pub(crate) struct ThreadForm;

impl Form for ThreadForm {
  const NAME: &'static str = "->";
  const USAGE: &'static str = "(-> value step ...)";

  fn analyze<E: Environment>(
    analyzer: &mut Analyzer<'_, E>,
    items: &[Datum],
    span: Span,
  ) -> Result<ExpressionKind> {
    let Some((value, steps)) = items.split_first() else {
      return Self::malformed(span);
    };

    if steps.len() > Analyzer::<'_, E>::MAX_DEPTH {
      return Err(CompileError::new(CompileErrorKind::Nested, span));
    }

    let datum = steps.iter().fold(value.clone(), |value, step| {
      let items = match &step.kind {
        DatumKind::Form(items) if !items.is_empty() => {
          let mut items = items.clone();
          items.insert(1, value);
          items
        }
        _ => vec![step.clone(), value],
      };

      Datum {
        kind: DatumKind::Form(items),
        span: step.span,
      }
    });

    Ok(analyzer.expression(&datum).kind)
  }
}
