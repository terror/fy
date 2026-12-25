use super::*;

pub(crate) struct PatternAnalyzer<'r, 'a, E: Environment> {
  analyzer: &'r mut Analyzer<'a, E>,
}

impl<'r, 'a, E: Environment> PatternAnalyzer<'r, 'a, E> {
  fn alternative(&mut self, datum: &Datum) -> Result<Pattern> {
    let mut names = Names::new();

    pattern_names(datum, &mut names)?;

    let scope = self.analyzer.resolver.scopes.last();

    for (name, _) in &names {
      scope[name].defined.set(false);
    }

    self.pattern(datum)
  }

  fn instance(
    &mut self,
    index: StructureId,
    items: &[Datum],
    span: Span,
  ) -> Result<Pattern> {
    let structure = self.analyzer.resolver.environment.structure(index).clone();

    let mut fields = Vec::new();

    let mut positional = 0;

    for item in items {
      if let DatumKind::Pair { key, label, value } = &item.kind {
        let Key::Symbol(name) = key else {
          return Err(CompileError::new(CompileErrorKind::Pattern, item.span));
        };

        let field = self.analyzer.resolver.environment.intern(&name.text);

        let Some(field) =
          structure.fields.position(|candidate| *candidate == field)
        else {
          return Err(CompileError::new(
            CompileErrorKind::UndefinedField {
              field: name.to_string(),
              name: structure.name,
              suggestion: Suggestion::closest(
                &name.text,
                structure.fields.iter().map(|field| {
                  self.analyzer.resolver.environment.name(*field).into()
                }),
              ),
            },
            *label,
          ));
        };

        fields.push((field, self.pair(key, *label, value.as_deref())?));
      } else {
        fields.push((FieldId::new(positional), self.pattern(item)?));

        positional += 1;
      }
    }

    if positional > 0 && positional != structure.positional {
      return Err(CompileError::new(
        CompileErrorKind::StructArity {
          actual: positional,
          expected: structure.positional,
          name: structure.name,
        },
        span,
      ));
    }

    Ok(Pattern::Instance {
      fields,
      structure: index,
    })
  }

  fn kind(&mut self, datum: &Datum) -> Result<Pattern> {
    let span = datum.span;

    Ok(match &datum.kind {
      DatumKind::Boolean(value) => Pattern::Constant(Literal::Boolean(*value)),
      DatumKind::Float(value) => Pattern::Constant(Literal::Float(*value)),
      DatumKind::Form(items) => {
        let Some((head, items)) = items.split_first() else {
          return Err(CompileError::new(CompileErrorKind::Pattern, span));
        };

        if head.is_keyword("or") && !items.is_empty() {
          Pattern::Or(
            items
              .iter()
              .map(|item| self.alternative(item))
              .collect::<Result<Vec<Pattern>>>()?,
          )
        } else if head.is_keyword("when") {
          let [pattern, test] = items else {
            return Err(CompileError::new(CompileErrorKind::Pattern, span));
          };

          Pattern::Guard {
            pattern: self.pattern(pattern)?.into(),
            test: self.analyzer.expression(test).into(),
          }
        } else {
          let structure = self.structure(head)?;

          self.instance(structure, items, span)?
        }
      }
      DatumKind::Integer(value) => Pattern::Constant(Literal::Integer(*value)),
      DatumKind::List(items) => {
        let (items, rest) = Self::split_rest(items)?;

        Pattern::List {
          items: items
            .iter()
            .map(|item| self.pattern(item))
            .collect::<Result<Vec<Pattern>>>()?,
          rest: rest
            .map(|rest| self.pattern(rest).map(Box::new))
            .transpose()?,
        }
      }
      DatumKind::Map(items) => {
        let (items, rest) = Self::split_rest(items)?;

        let entries = items
          .iter()
          .map(|item| {
            let DatumKind::Pair { key, label, value } = &item.kind else {
              return Err(CompileError::new(
                CompileErrorKind::Pattern,
                item.span,
              ));
            };

            Ok((
              Literal::from(key),
              self.pair(key, *label, value.as_deref())?,
            ))
          })
          .collect::<Result<Vec<(Literal, Pattern)>>>()?;

        Pattern::Map {
          entries,
          rest: rest
            .map(|rest| self.pattern(rest).map(Box::new))
            .transpose()?,
        }
      }
      DatumKind::Nil => Pattern::Constant(Literal::Nil),
      DatumKind::Prefixed {
        datum,
        prefix: Prefix::Quote,
      } => Pattern::Constant(Quoter::new(self.analyzer).quote(datum)?),
      DatumKind::String(segments) => match segments.as_slice() {
        [] => Pattern::Constant(Literal::String(String::new())),
        [Segment::Text(text)] => {
          Pattern::Constant(Literal::String(text.clone()))
        }
        _ => {
          return Err(CompileError::new(CompileErrorKind::Pattern, span));
        }
      },
      DatumKind::Symbol(_) if datum.is_keyword("_") => Pattern::Any,
      DatumKind::Symbol(name) if !is_capitalized(&name.text) => {
        self.analyzer.resolver.occurrence(name, span, false);
        self.variable(name)
      }
      DatumKind::Path { .. } | DatumKind::Symbol(_) => {
        let index = self.structure(datum)?;

        let structure = self.analyzer.resolver.environment.structure(index);

        if !structure.fields.is_empty() {
          return Err(CompileError::new(
            CompileErrorKind::StructPattern {
              name: structure.name.clone(),
            },
            span,
          ));
        }

        Pattern::Constant(Literal::Structure(index))
      }
      DatumKind::Accessor(_)
      | DatumKind::Arm { .. }
      | DatumKind::Ellipsis
      | DatumKind::Pair { .. }
      | DatumKind::Prefixed { .. }
      | DatumKind::Spread(_) => {
        return Err(CompileError::new(CompileErrorKind::Pattern, span));
      }
    })
  }

  pub(crate) fn new(analyzer: &'r mut Analyzer<'a, E>) -> Self {
    Self { analyzer }
  }

  fn pair(
    &mut self,
    key: &Key,
    label: Span,
    value: Option<&Datum>,
  ) -> Result<Pattern> {
    match (key, value) {
      (_, Some(value)) => self.pattern(value),
      (Key::Symbol(name), None) => {
        self.analyzer.resolver.occurrence(name, label, true);

        Ok(self.variable(name))
      }
      _ => unreachable!("only names can stand for their own values"),
    }
  }

  pub(crate) fn pattern(&mut self, datum: &Datum) -> Result<Pattern> {
    grow(|| self.kind(datum))
  }

  fn split_rest(items: &[Datum]) -> Result<(&[Datum], Option<&Datum>)> {
    let (items, rest) = match items.split_last() {
      Some((
        Datum {
          kind: DatumKind::Spread(rest),
          ..
        },
        items,
      )) => (items, Some(rest.as_ref())),
      _ => (items, None),
    };

    match items
      .iter()
      .find(|item| matches!(item.kind, DatumKind::Spread(_)))
    {
      Some(item) => Err(CompileError::new(
        CompileErrorKind::SpreadPosition,
        item.span,
      )),
      None => Ok((items, rest)),
    }
  }

  fn structure(&mut self, datum: &Datum) -> Result<StructureId> {
    let binding = match &datum.kind {
      DatumKind::Path { fields, object } => match &object.kind {
        DatumKind::Symbol(name)
          if fields.len() == 1
            && let Some(Reference::Binding(Binding::Module(module))) =
              self.analyzer.resolver.lookup(name) =>
        {
          self.analyzer.resolver.occurrence(name, object.span, false);
          self
            .analyzer
            .resolver
            .member(&module, &fields[0], object, datum.span);
          self
            .analyzer
            .resolver
            .exported(&module, &fields[0], datum.span)?
        }
        _ => {
          return Err(CompileError::new(CompileErrorKind::Pattern, datum.span));
        }
      },
      DatumKind::Symbol(name) => {
        self.analyzer.resolver.occurrence(name, datum.span, false);
        match self.analyzer.resolver.lookup(name) {
          Some(Reference::Binding(binding)) => binding,
          Some(Reference::Variable(_)) => {
            return Err(CompileError::new(
              CompileErrorKind::Pattern,
              datum.span,
            ));
          }
          None => {
            return Err(CompileError::new(
              self.analyzer.resolver.undefined(name),
              datum.span,
            ));
          }
        }
      }
      _ => {
        return Err(CompileError::new(CompileErrorKind::Pattern, datum.span));
      }
    };

    match binding {
      Binding::Structure(index) => Ok(index),
      _ => Err(CompileError::new(CompileErrorKind::Pattern, datum.span)),
    }
  }

  pub(crate) fn variable(&self, name: &Name) -> Pattern {
    let variable = self.analyzer.resolver.scopes.last()[name].clone();

    variable.defined.set(true);

    Pattern::Variable(variable)
  }
}
