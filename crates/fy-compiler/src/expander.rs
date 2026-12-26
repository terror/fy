use super::*;

pub(crate) struct Expander {
  budget: usize,
  pub(crate) expansion: Option<Rc<Expansion>>,
  runaway: bool,
  pub(crate) transformers: Vec<Rc<Transformer>>,
}

impl Expander {
  const BUDGET: usize = 1 << 20;
  const MAX_EXPANSIONS: usize = 128;

  pub(crate) fn expand<E: Environment>(
    &mut self,
    resolver: &mut Resolver<'_, E>,
    datum: &Datum,
  ) -> Result<Option<(Rc<Expansion>, Datum)>> {
    let DatumKind::Form(items) = &datum.kind else {
      return Ok(None);
    };

    let Some((head, items)) = items.split_first() else {
      return Ok(None);
    };

    let Some(transformer) = resolver.transformer(head) else {
      return Ok(None);
    };

    self.transformers.push(transformer.clone());

    let span = datum.span;

    self.runaway = self.expansion.as_ref().is_some_and(|expansion| {
      self.runaway || expansion.depth >= Self::MAX_EXPANSIONS
    });

    if self.runaway {
      return Err(CompileError::new(CompileErrorKind::MacroDepth, span));
    }

    let Some((rule, fragments)) = transformer
      .rules
      .iter()
      .find_map(|rule| Some((rule, rule.matches(items)?)))
    else {
      return Err(CompileError::new(
        CompileErrorKind::MacroArguments {
          usage: transformer
            .rules
            .iter()
            .map(|rule| format!("`{}`", rule.usage(&transformer.name)))
            .collect::<Vec<String>>()
            .join(" or "),
        },
        span,
      ));
    };

    let mark = resolver.environment.mark(&transformer.origin);

    let mut data = Transcriber {
      budget: &mut self.budget,
      mark,
      span,
    }
    .transcribe(&rule.template, &fragments)?;

    let expanded = if data.len() == 1 {
      data.pop().unwrap()
    } else {
      let mark = resolver.environment.mark(&Origin::Prelude);

      let begin = Datum {
        kind: DatumKind::Symbol(Name::from(CoreForm::Begin.name()).mark(mark)),
        span,
      };

      Datum {
        kind: DatumKind::Form(iter::once(begin).chain(data).collect()),
        span,
      }
    };

    if expanded.measure().depth > Lowerer::<'_, E>::MAX_DEPTH {
      return Err(CompileError::new(CompileErrorKind::MacroDepth, span));
    }

    Ok(Some((
      Expansion::new(&transformer.name, self.expansion.clone()),
      expanded,
    )))
  }

  pub(crate) fn locate(&self, error: CompileError) -> CompileError {
    if error.expansion.is_none() {
      CompileError {
        expansion: self.expansion.clone(),
        ..error
      }
    } else {
      error
    }
  }

  pub(crate) fn new() -> Self {
    Self {
      budget: Self::BUDGET,
      expansion: None,
      runaway: false,
      transformers: Vec::new(),
    }
  }
}
