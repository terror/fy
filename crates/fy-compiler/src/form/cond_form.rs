use super::*;

pub(crate) struct CondForm;

impl Form for CondForm {
  const NAME: &'static str = "cond";
  const USAGE: &'static str = "(cond test => result ... else => result)";

  fn analyze<E: Environment>(
    analyzer: &mut Analyzer<'_, E>,
    items: &[Datum],
    span: Span,
  ) -> Result<ExpressionKind> {
    let Some((last, arms)) = items.split_last() else {
      return Self::malformed(span);
    };

    let otherwise = match &last.kind {
      DatumKind::Arm { pattern, result } if pattern.is_keyword("else") => {
        result
      }
      _ => return Self::malformed(last.span),
    };

    let arms = arms
      .iter()
      .map(|datum| {
        let DatumKind::Arm { pattern, result } = &datum.kind else {
          return Self::malformed(datum.span);
        };

        Ok((
          analyzer.expression(pattern),
          analyzer.expression(result),
          datum.span,
        ))
      })
      .collect::<Result<Vec<(Expression, Expression, Span)>>>()?;

    let otherwise = analyzer.expression(otherwise);

    Ok(
      arms
        .into_iter()
        .rev()
        .fold(otherwise, |otherwise, (test, then, span)| Expression {
          kind: ExpressionKind::If {
            otherwise: otherwise.into(),
            test: test.into(),
            then: then.into(),
          },
          span,
        })
        .kind,
    )
  }
}
