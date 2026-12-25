use super::*;

impl<E: Environment> Analyzer<'_, E> {
  fn alternative(&mut self, datum: &Datum) -> Result<Pattern> {
    let mut names = Names::new();

    Self::names(datum, &mut names)?;

    let scope = self.scopes.last().unwrap();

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

  pub(super) fn create(
    &mut self,
    names: Names,
    hoisted: bool,
  ) -> Result<BTreeMap<Name, Rc<Variable>>> {
    let mut variables = BTreeMap::new();

    let function = self.functions.len() - 1;

    for (name, span) in names {
      let variable =
        Variable::new(self.environment.intern(&name.text), function, hoisted);

      if name.marks.is_empty() {
        variable.symbol.set(Some(self.index.symbols.push(Symbol {
          definition: Span::new(span.start, span.start + name.text.len()),
          exported: false,
          kind: SymbolKind::Variable,
          name: name.to_string(),
          scope: Some(self.scope),
          signature: None,
        })));
      }

      if variables.insert(name.clone(), variable).is_some() {
        return Self::fail(
          CompileErrorKind::Duplicate { name: name.text },
          span,
        );
      }
    }

    Ok(variables)
  }

  fn instance_pattern(
    &mut self,
    index: StructureId,
    items: &[Datum],
    span: Span,
  ) -> Result<Pattern> {
    let structure = self.environment.structure(index).clone();

    let mut fields = Vec::new();

    let mut positional = 0;

    for item in items {
      if let DatumKind::Pair { key, label, value } = &item.kind {
        let Key::Symbol(name) = key else {
          return Self::fail(CompileErrorKind::Pattern, item.span);
        };

        let field = self.environment.intern(name);

        let Some(field) =
          structure.fields.position(|candidate| *candidate == field)
        else {
          return Self::fail(
            CompileErrorKind::UndefinedField {
              field: name.clone(),
              name: structure.name,
              suggestion: Suggestion::closest(
                name,
                structure
                  .fields
                  .iter()
                  .map(|field| self.environment.name(*field).into()),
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

  pub(super) fn names(datum: &Datum, names: &mut Names) -> Result {
    match &datum.kind {
      DatumKind::Form(items) => {
        let Some((head, items)) = items.split_first() else {
          return Ok(());
        };

        match &head.kind {
          DatumKind::Symbol(name) if name == "or" => {
            let alternatives = items
              .iter()
              .map(|item| {
                let mut names = Names::new();
                Self::names(item, &mut names)?;
                names.sort_by(|(a, _), (b, _)| a.cmp(b));
                Ok(names)
              })
              .collect::<Result<Vec<Names>>>()?;

            if let Some((first, rest)) = alternatives.split_first() {
              let same = |other: &Names| {
                first
                  .iter()
                  .map(|(name, _)| name)
                  .eq(other.iter().map(|(name, _)| name))
              };

              if !rest.iter().all(same) {
                return Self::fail(CompileErrorKind::OrNames, datum.span);
              }

              names.extend(first.iter().cloned());
            }

            Ok(())
          }
          DatumKind::Symbol(name) if name == "when" => items
            .first()
            .map_or(Ok(()), |pattern| Self::names(pattern, names)),
          _ => items.iter().try_for_each(|item| Self::names(item, names)),
        }
      }
      DatumKind::List(items) | DatumKind::Map(items) => {
        items.iter().try_for_each(|item| Self::names(item, names))
      }
      DatumKind::Pair { key, label, value } => match (key, value) {
        (_, Some(value)) => Self::names(value, names),
        (Key::Symbol(name), None) => {
          names.push((name.as_str().into(), *label));
          Ok(())
        }
        _ => Ok(()),
      },
      DatumKind::Spread(datum) => Self::names(datum, names),
      DatumKind::Symbol(name) => {
        if name == "else" {
          return Self::fail(
            CompileErrorKind::Reserved {
              word: name.to_string(),
            },
            datum.span,
          );
        }

        if name != "_" && !Self::is_capitalized(&name.text) {
          names.push((name.clone(), datum.span));
        }

        Ok(())
      }
      _ => Ok(()),
    }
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
        let name = Name::from(name.as_str());

        self.occurrence(&name, label, true);

        Ok(self.variable_pattern(&name))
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

        match &head.kind {
          DatumKind::Symbol(name) if name == "or" && !items.is_empty() => {
            Pattern::Or(
              items
                .iter()
                .map(|item| self.alternative(item))
                .collect::<Result<Vec<Pattern>>>()?,
            )
          }
          DatumKind::Symbol(name) if name == "when" => {
            let [pattern, test] = items else {
              return Self::fail(CompileErrorKind::Pattern, span);
            };

            Pattern::Guard {
              pattern: self.pattern(pattern)?.into(),
              test: self.expression(test).into(),
            }
          }
          _ => {
            let structure = self.pattern_structure(head)?;

            self.instance_pattern(structure, items, span)?
          }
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
      DatumKind::Symbol(name) if name == "_" => Pattern::Any,
      DatumKind::Symbol(name) if !Self::is_capitalized(&name.text) => {
        self.occurrence(name, span, false);
        self.variable_pattern(name)
      }
      DatumKind::Path { .. } | DatumKind::Symbol(_) => {
        let index = self.pattern_structure(datum)?;

        let structure = self.environment.structure(index);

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
              self.lookup(name) =>
        {
          self.occurrence(name, object.span, false);
          self.member(&module, &fields[0], object, datum.span);
          self.exported(&module, &fields[0], datum.span)?
        }
        _ => return Self::fail(CompileErrorKind::Pattern, datum.span),
      },
      DatumKind::Symbol(name) => {
        self.occurrence(name, datum.span, false);
        match self.lookup(name) {
          Some(Reference::Binding(binding)) => binding,
          Some(Reference::Variable(_)) => {
            return Self::fail(CompileErrorKind::Pattern, datum.span);
          }
          None => {
            return Self::fail(self.undefined(name), datum.span);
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
    let variable = self.scopes.last().unwrap()[name].clone();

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
      Self::names(datum, &mut names)?;
    }

    self.create(names, hoisted)
  }
}
