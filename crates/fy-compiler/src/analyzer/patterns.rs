use super::*;

impl<E: Environment> Analyzer<'_, E> {
  fn alternative(&mut self, datum: &Datum) -> Result<Pattern> {
    let mut names = Names::new();

    pattern_names(datum, &mut names)?;

    let scope = self.resolver.scopes.last();

    for (name, _) in &names {
      scope[name].defined.set(false);
    }

    self.pattern(datum)
  }

  pub(super) fn arms(
    &mut self,
    data: &[Datum],
    form: CoreForm,
    span: Span,
  ) -> Result<Vec<(Pattern, Expression)>> {
    data
      .iter()
      .map(|datum| {
        let DatumKind::Arm { pattern, result } = &datum.kind else {
          return Self::malformed(form, datum.span);
        };

        self.isolate(datum.span, |this| {
          let variables =
            this.variables(iter::once(pattern.as_ref()), false)?;

          this.scoped(variables, |this| {
            Ok((this.pattern(pattern)?, this.expression(result)))
          })
        })
      })
      .collect::<Result<Vec<(Pattern, Expression)>>>()
      .and_then(|arms| {
        if arms.is_empty() {
          Self::malformed(form, span)
        } else {
          Ok(arms)
        }
      })
  }

  fn instance_pattern(
    &mut self,
    index: StructureId,
    items: &[Datum],
    span: Span,
  ) -> Result<Pattern> {
    let structure = self.resolver.environment.structure(index).clone();

    let mut fields = Vec::new();

    let mut positional = 0;

    for item in items {
      if let DatumKind::Pair { key, label, value } = &item.kind {
        let Key::Symbol(name) = key else {
          return Self::fail(CompileErrorKind::Pattern, item.span);
        };

        let field = self.resolver.environment.intern(&name.text);

        let Some(field) =
          structure.fields.position(|candidate| *candidate == field)
        else {
          return Self::fail(
            CompileErrorKind::UndefinedField {
              field: name.to_string(),
              name: structure.name,
              suggestion: Suggestion::closest(
                &name.text,
                structure
                  .fields
                  .iter()
                  .map(|field| self.resolver.environment.name(*field).into()),
              ),
            },
            *label,
          );
        };

        fields.push((field, self.pair_pattern(key, *label, value.as_deref())?));
      } else {
        fields.push((FieldId::new(positional), self.pattern(item)?));

        positional += 1;
      }
    }

    if positional > 0 && positional != structure.positional {
      return Self::fail(
        CompileErrorKind::StructArity {
          actual: positional,
          expected: structure.positional,
          name: structure.name,
        },
        span,
      );
    }

    Ok(Pattern::Instance {
      fields,
      structure: index,
    })
  }

  fn pair_pattern(
    &mut self,
    key: &Key,
    label: Span,
    value: Option<&Datum>,
  ) -> Result<Pattern> {
    match (key, value) {
      (_, Some(value)) => self.pattern(value),
      (Key::Symbol(name), None) => {
        self.resolver.occurrence(name, label, true);

        Ok(self.variable_pattern(name))
      }
      _ => unreachable!("only names can stand for their own values"),
    }
  }

  pub(super) fn pattern(&mut self, datum: &Datum) -> Result<Pattern> {
    grow(|| self.pattern_kind(datum))
  }

  fn pattern_kind(&mut self, datum: &Datum) -> Result<Pattern> {
    let span = datum.span;

    Ok(match &datum.kind {
      DatumKind::Boolean(value) => Pattern::Constant(Literal::Boolean(*value)),
      DatumKind::Float(value) => Pattern::Constant(Literal::Float(*value)),
      DatumKind::Form(items) => {
        let Some((head, items)) = items.split_first() else {
          return Self::fail(CompileErrorKind::Pattern, span);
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
            return Self::fail(CompileErrorKind::Pattern, span);
          };

          Pattern::Guard {
            pattern: self.pattern(pattern)?.into(),
            test: self.expression(test).into(),
          }
        } else {
          let structure = self.pattern_structure(head)?;

          self.instance_pattern(structure, items, span)?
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
              return Self::fail(CompileErrorKind::Pattern, item.span);
            };

            Ok((
              Self::key(key),
              self.pair_pattern(key, *label, value.as_deref())?,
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
      } => Pattern::Constant(self.quote(datum)?),
      DatumKind::String(segments) => match segments.as_slice() {
        [] => Pattern::Constant(Literal::String(String::new())),
        [Segment::Text(text)] => {
          Pattern::Constant(Literal::String(text.clone()))
        }
        _ => return Self::fail(CompileErrorKind::Pattern, span),
      },
      DatumKind::Symbol(_) if datum.is_keyword("_") => Pattern::Any,
      DatumKind::Symbol(name) if !is_capitalized(&name.text) => {
        self.resolver.occurrence(name, span, false);
        self.variable_pattern(name)
      }
      DatumKind::Path { .. } | DatumKind::Symbol(_) => {
        let index = self.pattern_structure(datum)?;

        let structure = self.resolver.environment.structure(index);

        if !structure.fields.is_empty() {
          return Self::fail(
            CompileErrorKind::StructPattern {
              name: structure.name.clone(),
            },
            span,
          );
        }

        Pattern::Constant(Literal::Structure(index))
      }
      DatumKind::Accessor(_)
      | DatumKind::Arm { .. }
      | DatumKind::Ellipsis
      | DatumKind::Pair { .. }
      | DatumKind::Prefixed { .. }
      | DatumKind::Spread(_) => {
        return Self::fail(CompileErrorKind::Pattern, span);
      }
    })
  }

  fn pattern_structure(&mut self, datum: &Datum) -> Result<StructureId> {
    let binding = match &datum.kind {
      DatumKind::Path { fields, object } => match &object.kind {
        DatumKind::Symbol(name)
          if fields.len() == 1
            && let Some(Reference::Binding(Binding::Module(module))) =
              self.resolver.lookup(name) =>
        {
          self.resolver.occurrence(name, object.span, false);
          self
            .resolver
            .member(&module, &fields[0], object, datum.span);
          self.exported(&module, &fields[0], datum.span)?
        }
        _ => return Self::fail(CompileErrorKind::Pattern, datum.span),
      },
      DatumKind::Symbol(name) => {
        self.resolver.occurrence(name, datum.span, false);
        match self.resolver.lookup(name) {
          Some(Reference::Binding(binding)) => binding,
          Some(Reference::Variable(_)) => {
            return Self::fail(CompileErrorKind::Pattern, datum.span);
          }
          None => {
            return Self::fail(self.resolver.undefined(name), datum.span);
          }
        }
      }
      _ => return Self::fail(CompileErrorKind::Pattern, datum.span),
    };

    match binding {
      Binding::Structure(index) => Ok(index),
      _ => Self::fail(CompileErrorKind::Pattern, datum.span),
    }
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
      Some(item) => Self::fail(CompileErrorKind::SpreadPosition, item.span),
      None => Ok((items, rest)),
    }
  }

  pub(super) fn variable_pattern(&self, name: &Name) -> Pattern {
    let variable = self.resolver.scopes.last()[name].clone();

    variable.defined.set(true);

    Pattern::Variable(variable)
  }

  pub(super) fn variables<'d>(
    &mut self,
    data: impl Iterator<Item = &'d Datum>,
    hoisted: bool,
  ) -> Result<BTreeMap<Name, Rc<Variable>>> {
    let mut names = Names::new();

    for datum in data {
      pattern_names(datum, &mut names)?;
    }

    self.resolver.create(names, hoisted, self.scope)
  }
}
