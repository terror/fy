use super::*;

pub(crate) struct TryForm;

impl Form for TryForm {
  const NAME: &'static str = "try";
  const USAGE: &'static str =
    "(try body ... (catch pattern => result ...) (finally body ...))";

  fn analyze<E: Environment>(
    analyzer: &mut Analyzer<'_, E>,
    items: &[Datum],
    span: Span,
  ) -> Result<ExpressionKind> {
    let clause = |datum: &Datum, name: &str| match &datum.kind {
      DatumKind::Form(items) => match items.split_first() {
        Some((head, items)) if head.is_keyword(name) => Some(items.to_vec()),
        _ => None,
      },
      _ => None,
    };

    let finally = items.last().and_then(|datum| clause(datum, "finally"));

    let items = &items[..items.len() - usize::from(finally.is_some())];

    let catch = items.last().and_then(|datum| clause(datum, "catch"));

    let items = &items[..items.len() - usize::from(catch.is_some())];

    if finally.is_none() && catch.is_none() {
      return Self::malformed(span);
    }

    Ok(ExpressionKind::Try {
      body: analyzer.body(items, span)?.into(),
      catch: catch
        .map(|arms| MatchForm::arms(analyzer, &arms, Self::USAGE, span))
        .transpose()?
        .unwrap_or_default(),
      finally: finally
        .map(|body| analyzer.body(&body, span).map(Box::new))
        .transpose()?,
    })
  }
}
