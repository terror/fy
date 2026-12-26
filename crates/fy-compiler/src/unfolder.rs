use super::*;

pub(crate) struct Unfolder<'r, 'a, E: Environment> {
  defined: BTreeSet<Name>,
  level: Level,
  lowerer: &'r mut Lowerer<'a, E>,
}

impl<'r, 'a, E: Environment> Unfolder<'r, 'a, E> {
  fn flatten<'d>(
    &mut self,
    statements: Vec<Statement<'d>>,
  ) -> Vec<Statement<'d>> {
    for Statement { datum, .. } in &statements {
      let names = match self.lowerer.resolver.core(datum) {
        Some((CoreForm::Define | CoreForm::DefineOnce, [target, ..])) => {
          target_names(target).unwrap_or_default()
        }
        _ => Names::new(),
      };

      self.defined.extend(names.into_iter().map(|(name, _)| name));
    }

    statements
      .into_iter()
      .flat_map(|statement| {
        if self.is_shadowed(&statement.datum)
          || !matches!(
            self.lowerer.resolver.core(&statement.datum),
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

        self.flatten(Statement::sequence(items, expansion.as_ref()))
      })
      .collect()
  }

  pub(crate) fn into_level(self) -> Level {
    self.level
  }

  fn is_shadowed(&self, datum: &Datum) -> bool {
    matches!(
      &datum.kind,
      DatumKind::Form(items) if matches!(
        items.first(),
        Some(Datum { kind: DatumKind::Symbol(name), .. })
          if self.defined.contains(name)
      )
    )
  }

  pub(crate) fn new(lowerer: &'r mut Lowerer<'a, E>, level: Level) -> Self {
    Self {
      defined: BTreeSet::new(),
      level,
      lowerer,
    }
  }

  fn prepare(
    lowerer: &mut Lowerer<'_, E>,
    datum: &Datum,
    declared: &mut BTreeSet<Name>,
  ) -> Result {
    if let Some((form, items)) = lowerer.resolver.core(datum) {
      form.prepare(lowerer, items, datum.span, declared)?;
    }

    Ok(())
  }

  pub(crate) fn unfold<'d>(
    &mut self,
    statements: Vec<Statement<'d>>,
  ) -> Vec<Statement<'d>> {
    let statements = self.flatten(statements);

    if let Level::Top(declared) = &mut self.level {
      for Statement { datum, expansion } in &statements {
        let result = self.lowerer.expanding(expansion.clone(), |lowerer| {
          Self::prepare(lowerer, datum, declared)
        });

        if let Err(error) = result {
          self.lowerer.report(error);
        }

        if !self.lowerer.tolerant && !self.lowerer.failures.is_empty() {
          return Vec::new();
        }
      }
    }

    let mut unfolded = Vec::new();

    for statement in statements {
      if self.is_shadowed(&statement.datum) {
        unfolded.push(statement);
        continue;
      }

      let result =
        self
          .lowerer
          .expanding(statement.expansion.clone(), |lowerer| {
            lowerer
              .expander
              .expand(&mut lowerer.resolver, &statement.datum)
          });

      match result {
        Err(error) => self.lowerer.report(error),
        Ok(None) => unfolded.push(statement),
        Ok(Some((expansion, datum))) => {
          let statements =
            Statement::sequence(vec![Cow::Owned(datum)], Some(&expansion));

          unfolded.extend(self.unfold(statements));
        }
      }
    }

    unfolded
  }
}
