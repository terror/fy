use super::*;

impl<E: Environment> Analyzer<'_, E> {
  const MAX_EXPANSIONS: usize = 128;

  pub(super) fn expand(
    &mut self,
    datum: &Datum,
  ) -> Result<Option<(Rc<Expansion>, Datum)>> {
    let DatumKind::Form(items) = &datum.kind else {
      return Ok(None);
    };

    let Some((head, items)) = items.split_first() else {
      return Ok(None);
    };

    let Some(transformer) = self.transformer(head) else {
      return Ok(None);
    };

    self.transformers.push(transformer.clone());

    let span = datum.span;

    self.runaway = self.expansion.as_ref().is_some_and(|expansion| {
      self.runaway || expansion.depth >= Self::MAX_EXPANSIONS
    });

    if self.runaway {
      return Self::fail(CompileErrorKind::MacroDepth, span);
    }

    let Some((rule, fragments)) = transformer
      .rules
      .iter()
      .find_map(|rule| Some((rule, rule.matches(items)?)))
    else {
      return Self::fail(
        CompileErrorKind::MacroArguments {
          usage: transformer
            .rules
            .iter()
            .map(|rule| format!("`{}`", rule.usage(&transformer.name)))
            .collect::<Vec<String>>()
            .join(" or "),
        },
        span,
      );
    };

    let mark = self.resolver.environment.mark(&transformer.origin);

    let mut data = Expander {
      budget: &mut self.budget,
      mark,
      span,
    }
    .expand(&rule.template, &fragments)?;

    let expanded = if data.len() == 1 {
      data.pop().unwrap()
    } else {
      let mark = self.resolver.environment.mark(&Origin::Prelude);

      let begin = Datum {
        kind: DatumKind::Symbol(Name::from(CoreForm::Begin.name()).mark(mark)),
        span,
      };

      Datum {
        kind: DatumKind::Form(iter::once(begin).chain(data).collect()),
        span,
      }
    };

    if expanded.measure().depth > Self::MAX_DEPTH {
      return Self::fail(CompileErrorKind::MacroDepth, span);
    }

    Ok(Some((
      Expansion::new(&transformer.name, self.expansion.clone()),
      expanded,
    )))
  }

  pub(super) fn expanding<T>(
    &mut self,
    expansion: Option<Rc<Expansion>>,
    f: impl FnOnce(&mut Self) -> Result<T>,
  ) -> Result<T> {
    let outer = mem::replace(&mut self.expansion, expansion);

    let result = f(self).map_err(|error| self.locate(error));

    self.expansion = outer;

    result
  }

  fn flatten<'d>(
    &self,
    statements: Vec<Statement<'d>>,
    defined: &mut BTreeSet<Name>,
  ) -> Vec<Statement<'d>> {
    for Statement { datum, .. } in &statements {
      let names = match self.resolver.core(datum) {
        Some((CoreForm::Define | CoreForm::DefineOnce, [target, ..])) => {
          target_names(target).unwrap_or_default()
        }
        _ => Names::new(),
      };

      defined.extend(names.into_iter().map(|(name, _)| name));
    }

    statements
      .into_iter()
      .flat_map(|statement| {
        if Self::is_shadowed(&statement.datum, defined)
          || !matches!(
            self.resolver.core(&statement.datum),
            Some((CoreForm::Begin, items)) if !items.is_empty()
          )
        {
          return vec![statement];
        }

        let Statement { datum, expansion } = statement;

        let items = match datum {
          Cow::Borrowed(Datum {
            kind: DatumKind::Form(items),
            ..
          }) => items[1..].iter().map(Cow::Borrowed).collect(),
          Cow::Owned(Datum {
            kind: DatumKind::Form(items),
            ..
          }) => items.into_iter().skip(1).map(Cow::Owned).collect(),
          _ => unreachable!("core forms are forms"),
        };

        self.flatten(Self::statements(items, expansion.as_ref()), defined)
      })
      .collect()
  }

  fn is_shadowed(datum: &Datum, defined: &BTreeSet<Name>) -> bool {
    matches!(
      &datum.kind,
      DatumKind::Form(items) if matches!(
        items.first(),
        Some(Datum { kind: DatumKind::Symbol(name), .. })
          if defined.contains(name)
      )
    )
  }

  fn locate(&self, error: CompileError) -> CompileError {
    if error.expansion.is_none() {
      CompileError {
        expansion: self.expansion.clone(),
        ..error
      }
    } else {
      error
    }
  }

  fn macro_definition(
    &mut self,
    items: &[Datum],
    span: Span,
  ) -> Result<(Name, Span, Transformer)> {
    let Some((target, templates)) = items.split_first() else {
      return Self::malformed(CoreForm::Macro, span);
    };

    if templates.is_empty() {
      return Self::malformed(CoreForm::Macro, span);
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
          return Self::malformed(CoreForm::Macro, target.span);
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
              Self::malformed(CoreForm::Macro, datum.span)
            }
          })
          .collect::<Result<Vec<Rule>>>()?;

        (name, target.span, rules)
      }
      _ => return Self::malformed(CoreForm::Macro, target.span),
    };

    if is_capitalized(&name.text) {
      return Self::fail(CompileErrorKind::Capitalized, name_span);
    }

    if matches!(name.text.as_str(), "_" | "else") {
      return Self::fail(
        CompileErrorKind::Reserved {
          word: name.to_string(),
        },
        name_span,
      );
    }

    Ok((
      name.clone(),
      name_span,
      Transformer {
        name: name.to_string(),
        origin: self.resolver.origin.clone(),
        rules,
      },
    ))
  }

  fn prepare(
    &mut self,
    datum: &Datum,
    declared: &mut BTreeSet<Name>,
  ) -> Result {
    match self.resolver.core(datum) {
      Some((CoreForm::Import, items)) => {
        for ((name, span), binding, kind) in self.import(items, datum.span)? {
          match Self::claim(declared, &name, span) {
            Ok(()) => {
              self.resolver.symbol_global(&name, span, kind, None);
              self.resolver.namespace.bindings.insert(name, binding);
            }
            Err(error) => self.report(error),
          }
        }
      }
      Some((CoreForm::Macro, items)) => {
        let (name, span, transformer) =
          self.macro_definition(items, datum.span)?;

        Self::claim(declared, &name, span)?;

        let signature = Some(items[0].span);

        self
          .resolver
          .symbol_global(&name, span, SymbolKind::Macro, signature);

        self
          .resolver
          .namespace
          .bindings
          .insert(name, Binding::Macro(transformer.into()));
      }
      _ => {}
    }

    Ok(())
  }

  pub(super) fn report(&mut self, error: CompileError) {
    let error = self.locate(error);

    let repeated = error.expansion.is_some()
      && self
        .errors
        .iter()
        .any(|known| known.kind == error.kind && known.span == error.span);

    if !repeated {
      self.errors.push(error);
    }
  }

  pub(super) fn statements<'d>(
    data: Vec<Cow<'d, Datum>>,
    expansion: Option<&Rc<Expansion>>,
  ) -> Vec<Statement<'d>> {
    data
      .into_iter()
      .map(|datum| Statement {
        datum,
        expansion: expansion.cloned(),
      })
      .collect()
  }

  fn transformer(&mut self, head: &Datum) -> Option<Rc<Transformer>> {
    match &head.kind {
      DatumKind::Path { fields, object } => {
        let ([field], DatumKind::Symbol(name)) =
          (fields.as_slice(), &object.kind)
        else {
          return None;
        };

        let Some(Reference::Binding(Binding::Module(module))) =
          self.resolver.lookup(name)
        else {
          return None;
        };

        let field = Name::from(field.as_str());

        let transformer = self
          .resolver
          .environment
          .namespace(&module)
          .filter(|namespace| namespace.exports.contains(&field))
          .and_then(|namespace| match namespace.bindings.get(&field)? {
            Binding::Macro(transformer) => Some(transformer.clone()),
            Binding::Global { .. }
            | Binding::Host
            | Binding::Module(_)
            | Binding::Structure(_) => None,
          })?;

        self.resolver.occurrence(name, object.span, false);

        self
          .resolver
          .member(&module, &field.text, object, head.span);

        Some(transformer)
      }
      DatumKind::Symbol(name) => {
        let Some(Reference::Binding(Binding::Macro(transformer))) =
          self.resolver.lookup(name)
        else {
          return None;
        };

        self.resolver.occurrence(name, head.span, false);

        Some(transformer)
      }
      _ => None,
    }
  }

  pub(super) fn unfold<'d>(
    &mut self,
    statements: Vec<Statement<'d>>,
    level: &mut Level,
    defined: &mut BTreeSet<Name>,
  ) -> Vec<Statement<'d>> {
    let statements = self.flatten(statements, defined);

    if let Level::Top(declared) = level {
      for Statement { datum, expansion } in &statements {
        let result = self
          .expanding(expansion.clone(), |this| this.prepare(datum, declared));

        if let Err(error) = result {
          self.report(error);
        }

        if !self.tolerant && !self.failures.is_empty() {
          return Vec::new();
        }
      }
    }

    let mut unfolded = Vec::new();

    for statement in statements {
      if Self::is_shadowed(&statement.datum, defined) {
        unfolded.push(statement);
        continue;
      }

      let result = self.expanding(statement.expansion.clone(), |this| {
        this.expand(&statement.datum)
      });

      match result {
        Err(error) => self.report(error),
        Ok(None) => unfolded.push(statement),
        Ok(Some((expansion, datum))) => {
          let statements =
            Self::statements(vec![Cow::Owned(datum)], Some(&expansion));

          unfolded.extend(self.unfold(statements, level, defined));
        }
      }
    }

    unfolded
  }
}
