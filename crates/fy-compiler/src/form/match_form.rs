use super::*;

pub(crate) struct MatchForm;

impl MatchForm {
  pub(crate) fn arms<E: Environment>(
    lowerer: &mut Lowerer<'_, E>,
    data: &[Datum],
    usage: &'static str,
    span: Span,
  ) -> Result<Vec<(Pattern, Expression)>> {
    data
      .iter()
      .map(|datum| {
        let DatumKind::Arm { pattern, result } = &datum.kind else {
          return Err(CompileError::new(
            CompileErrorKind::Malformed { usage },
            datum.span,
          ));
        };

        lowerer.isolate(datum.span, |this| {
          let variables =
            this.variables(iter::once(pattern.as_ref()), false)?;

          this.scoped(variables, |this| {
            Ok((
              PatternLowerer::new(this).pattern(pattern)?,
              this.expression(result),
            ))
          })
        })
      })
      .collect::<Result<Vec<(Pattern, Expression)>>>()
      .and_then(|arms| {
        if arms.is_empty() {
          Err(CompileError::new(
            CompileErrorKind::Malformed { usage },
            span,
          ))
        } else {
          Ok(arms)
        }
      })
  }
}

impl Form for MatchForm {
  const NAME: &'static str = "match";
  const USAGE: &'static str = "(match value pattern => result ...)";

  fn lower<E: Environment>(
    lowerer: &mut Lowerer<'_, E>,
    items: &[Datum],
    span: Span,
  ) -> Result<ExpressionKind> {
    let Some((value, arms)) = items.split_first() else {
      return Self::malformed(span);
    };

    Ok(ExpressionKind::Match {
      value: lowerer.expression(value).into(),
      arms: Self::arms(lowerer, arms, Self::USAGE, span)?,
    })
  }
}
