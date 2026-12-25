use super::*;

pub(crate) struct MacroForm;

impl MacroForm {
  fn definition<E: Environment>(
    analyzer: &mut Analyzer<'_, E>,
    items: &[Datum],
    span: Span,
  ) -> Result<(Name, Span, Transformer)> {
    let Some((target, templates)) = items.split_first() else {
      return Self::malformed(span);
    };

    if templates.is_empty() {
      return Self::malformed(span);
    }

    let (name, name_span, rules) = match &target.kind {
      DatumKind::Form(items) => {
        let Some((
          Datum {
            kind: DatumKind::Symbol(name),
            span,
          },
          pattern,
        )) = items.split_first()
        else {
          return Self::malformed(target.span);
        };

        (name, *span, vec![Rule::new(pattern, templates)?])
      }
      DatumKind::Symbol(name) => {
        let rules = templates
          .iter()
          .map(|datum| {
            if let DatumKind::Arm { pattern, result } = &datum.kind
              && let DatumKind::Form(items) = &pattern.kind
              && let Some((head, pattern)) = items.split_first()
              && matches!(&head.kind, DatumKind::Symbol(other) if other == name)
            {
              Rule::new(pattern, slice::from_ref(result))
            } else {
              Self::malformed(datum.span)
            }
          })
          .collect::<Result<Vec<Rule>>>()?;

        (name, target.span, rules)
      }
      _ => return Self::malformed(target.span),
    };

    if is_capitalized(&name.text) {
      return Err(CompileError::new(CompileErrorKind::Capitalized, name_span));
    }

    if matches!(name.text.as_str(), "_" | "else") {
      return Err(CompileError::new(
        CompileErrorKind::Reserved {
          word: name.to_string(),
        },
        name_span,
      ));
    }

    Ok((
      name.clone(),
      name_span,
      Transformer {
        name: name.to_string(),
        origin: analyzer.resolver.origin.clone(),
        rules,
      },
    ))
  }
}

impl Form for MacroForm {
  const NAME: &'static str = "macro";
  const PLACEMENT: Placement = Placement::Top;
  const USAGE: &'static str = "(macro (name pattern ...) body ...)";

  fn analyze<E: Environment>(
    analyzer: &mut Analyzer<'_, E>,
    items: &[Datum],
    _span: Span,
  ) -> Result<ExpressionKind> {
    TemplateChecker::new(&mut analyzer.resolver).templates(items);
    Ok(ExpressionKind::Constant(Literal::Nil))
  }

  fn prepare<E: Environment>(
    analyzer: &mut Analyzer<'_, E>,
    items: &[Datum],
    span: Span,
    declared: &mut BTreeSet<Name>,
  ) -> Result {
    let (name, span, transformer) = Self::definition(analyzer, items, span)?;

    claim(declared, &name, span)?;

    let signature = Some(items[0].span);

    analyzer
      .resolver
      .symbol_global(&name, span, SymbolKind::Macro, signature);

    analyzer
      .resolver
      .namespace
      .bindings
      .insert(name, Binding::Macro(transformer.into()));

    Ok(())
  }
}
