use super::*;

impl<E: Environment> Analyzer<'_, E> {
  fn assignment(
    &mut self,
    target: &Datum,
    value: Expression,
    form: CoreForm,
  ) -> Result<ExpressionKind> {
    match &target.kind {
      DatumKind::Path { fields, object } => {
        let (object, fields) = self.path(object, fields, target.span)?;

        let Some((name, fields)) = fields.split_last() else {
          return Self::fail(
            CompileErrorKind::NotAssignable {
              name: Self::path_name(target),
            },
            target.span,
          );
        };

        let object = self.accesses(object, fields);

        Ok(ExpressionKind::AssignField {
          name: self.environment.intern(name),
          object: object.into(),
          value: value.into(),
        })
      }
      DatumKind::Symbol(name) => {
        self.occurrence(name, target.span, false);
        match self.lookup(name) {
          Some(Reference::Binding(Binding::Global {
            assignable: true,
            index,
          })) => Ok(ExpressionKind::AssignGlobal {
            index,
            value: value.into(),
          }),
          Some(Reference::Binding(_)) => Self::fail(
            CompileErrorKind::NotAssignable {
              name: name.to_string(),
            },
            target.span,
          ),
          Some(Reference::Variable(variable)) => {
            self.capture(&variable, target.span)?;

            variable.assigned.set(true);

            Ok(ExpressionKind::Assign {
              value: value.into(),
              variable,
            })
          }
          None => Self::fail(
            CompileErrorKind::Undefined {
              name: name.to_string(),
            },
            target.span,
          ),
        }
      }
      _ => Self::malformed(form, target.span),
    }
  }

  fn body(&mut self, data: &[Datum], span: Span) -> Result<Expression> {
    let statements = self.unfold(
      Self::statements(
        data.iter().map(Cow::Borrowed).collect(),
        &self.expansions,
      ),
      &mut Level::Body,
      &mut BTreeSet::new(),
    );

    let mut names = Names::new();

    for Statement { datum, expansions } in &statements {
      self.expanding(expansions.clone(), |this| {
        match this.core(datum) {
          Some((CoreForm::Define, [target, ..])) => {
            names.extend(Self::target_names(target)?);
          }
          Some((
            form @ (CoreForm::DefineOnce
            | CoreForm::Export
            | CoreForm::Import
            | CoreForm::Macro
            | CoreForm::Struct),
            _,
          )) => {
            return Self::fail(
              CompileErrorKind::TopLevel { form: form.name() },
              datum.span,
            );
          }
          _ => {}
        }

        Ok(())
      })?;
    }

    let variables = self.create(names, true)?;

    for Statement { datum, .. } in &statements {
      if let Some((CoreForm::Define, [target, ..])) = self.core(datum)
        && let DatumKind::Form(items) = &target.kind
        && Self::is_function(target)
        && let DatumKind::Symbol(name) = &items[0].kind
        && let Some(symbol) = variables[name].symbol.get()
      {
        let symbol = &mut self.index.symbols[symbol];
        symbol.kind = SymbolKind::Function;
        symbol.signature = Some(target.span);
      }
    }

    let mut expressions = self.scoped(variables.clone(), |this| {
      statements
        .iter()
        .map(|Statement { datum, expansions }| {
          this.expanding(expansions.clone(), |this| match this.core(datum) {
            Some((CoreForm::Define, items)) => this.local(items, datum.span),
            _ => Ok(this.expression(datum)),
          })
        })
        .collect::<Result<Vec<Expression>>>()
    })?;

    if variables.is_empty() && expressions.len() == 1 {
      return Ok(expressions.pop().unwrap());
    }

    Ok(Expression {
      kind: ExpressionKind::Block {
        expressions,
        variables: variables.into_values().collect(),
      },
      span,
    })
  }

  fn cond(&mut self, items: &[Datum], span: Span) -> Result<ExpressionKind> {
    let Some((last, arms)) = items.split_last() else {
      return Self::malformed(CoreForm::Cond, span);
    };

    let otherwise = match &last.kind {
      DatumKind::Arm { pattern, result }
        if pattern.kind == DatumKind::Symbol("else".into()) =>
      {
        result
      }
      _ => return Self::malformed(CoreForm::Cond, last.span),
    };

    let arms = arms
      .iter()
      .map(|datum| {
        let DatumKind::Arm { pattern, result } = &datum.kind else {
          return Self::malformed(CoreForm::Cond, datum.span);
        };

        Ok((
          self.expression(pattern),
          self.expression(result),
          datum.span,
        ))
      })
      .collect::<Result<Vec<(Expression, Expression, Span)>>>()?;

    let otherwise = self.expression(otherwise);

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

  pub(super) fn core_form(
    &mut self,
    form: CoreForm,
    items: &[Datum],
    span: Span,
  ) -> Result<ExpressionKind> {
    match form {
      CoreForm::And => Ok(ExpressionKind::And(self.expressions(items))),
      CoreForm::Begin => Ok(self.body(items, span)?.kind),
      CoreForm::Cond => self.cond(items, span),
      CoreForm::Define
      | CoreForm::DefineOnce
      | CoreForm::Export
      | CoreForm::Import
      | CoreForm::Macro
      | CoreForm::Struct => {
        Self::fail(CompileErrorKind::Misplaced { form: form.name() }, span)
      }
      CoreForm::Fn => match items {
        [
          Datum {
            kind: DatumKind::Form(parameters),
            ..
          },
          body @ ..,
        ] => Ok(ExpressionKind::Lambda(
          self.lambda("", parameters, body, span)?,
        )),
        _ => Self::malformed(form, span),
      },
      CoreForm::For => match items {
        [
          Datum {
            kind: DatumKind::Form(bindings),
            ..
          },
          body @ ..,
        ] if !bindings.is_empty() => self.for_loop(bindings, body, span),
        _ => Self::malformed(form, span),
      },
      CoreForm::If => {
        let [test, then, otherwise] = items else {
          return Self::malformed(form, span);
        };

        Ok(ExpressionKind::If {
          test: self.expression(test).into(),
          then: self.expression(then).into(),
          otherwise: self.expression(otherwise).into(),
        })
      }
      CoreForm::Let => match items {
        [
          Datum {
            kind: DatumKind::Form(bindings),
            ..
          },
          body @ ..,
        ] => self.let_form(bindings, body, span),
        [
          Datum {
            kind: DatumKind::Symbol(name),
            span: name_span,
          },
          Datum {
            kind: DatumKind::Form(bindings),
            ..
          },
          body @ ..,
        ] => self.named_let((name, *name_span), bindings, body, span),
        _ => Self::malformed(form, span),
      },
      CoreForm::Match => {
        let Some((value, arms)) = items.split_first() else {
          return Self::malformed(form, span);
        };

        Ok(ExpressionKind::Match {
          value: self.expression(value).into(),
          arms: self.arms(arms, form, span)?,
        })
      }
      CoreForm::Or => Ok(ExpressionKind::Or(self.expressions(items))),
      CoreForm::Quote => {
        let [datum] = items else {
          return Self::malformed(form, span);
        };

        Ok(ExpressionKind::Constant(self.quote(datum)?))
      }
      CoreForm::Set => {
        let [target, value] = items else {
          return Self::malformed(form, span);
        };

        let value = self.expression(value);

        self.assignment(target, value, form)
      }
      CoreForm::Thread => {
        let Some((value, steps)) = items.split_first() else {
          return Self::malformed(form, span);
        };

        if steps.len() > Self::MAX_DEPTH {
          return Self::fail(CompileErrorKind::Nested, span);
        }

        let datum = steps.iter().fold(value.clone(), |value, step| {
          let items = match &step.kind {
            DatumKind::Form(items) if !items.is_empty() => {
              let mut items = items.clone();
              items.insert(1, value);
              items
            }
            _ => vec![step.clone(), value],
          };

          Datum {
            kind: DatumKind::Form(items),
            span: step.span,
          }
        });

        Ok(self.expression(&datum).kind)
      }
      CoreForm::Try => self.try_form(items, span),
      CoreForm::Unless => {
        let Some((test, body)) = items.split_first() else {
          return Self::malformed(form, span);
        };

        Ok(ExpressionKind::If {
          test: self.expression(test).into(),
          then: Self::nil(span).into(),
          otherwise: self.body(body, span)?.into(),
        })
      }
      CoreForm::Update => {
        let [target, function, arguments @ ..] = items else {
          return Self::malformed(form, span);
        };

        if let DatumKind::Path { object, .. } = &target.kind
          && !matches!(object.kind, DatumKind::Symbol(_))
        {
          return Self::malformed(form, target.span);
        }

        let value = Datum {
          kind: DatumKind::Form(
            [function, target]
              .into_iter()
              .chain(arguments)
              .cloned()
              .collect(),
          ),
          span,
        };

        let value = self.expression(&value);

        self.assignment(target, value, form)
      }
      CoreForm::When => {
        let Some((test, body)) = items.split_first() else {
          return Self::malformed(form, span);
        };

        Ok(ExpressionKind::If {
          test: self.expression(test).into(),
          then: self.body(body, span)?.into(),
          otherwise: Self::nil(span).into(),
        })
      }
      CoreForm::While => {
        let Some((test, body)) = items.split_first() else {
          return Self::malformed(form, span);
        };

        Ok(ExpressionKind::While {
          test: self.expression(test).into(),
          body: self.body(body, span)?.into(),
        })
      }
      CoreForm::With => {
        let Some((object, entries)) = items.split_first() else {
          return Self::malformed(form, span);
        };

        Ok(ExpressionKind::With {
          object: self.expression(object).into(),
          entries: self.entries(entries, form)?,
        })
      }
    }
  }

  fn for_loop(
    &mut self,
    bindings: &[Datum],
    body: &[Datum],
    span: Span,
  ) -> Result<ExpressionKind> {
    let [name, list, bindings @ ..] = bindings else {
      return Self::malformed(CoreForm::For, span);
    };

    let list = self.expression(list);

    let variables = self.variables(iter::once(name), false)?;

    let (pattern, body) = self.scoped(variables, |this| {
      let pattern = this.pattern(name)?;

      let body = if bindings.is_empty() {
        this.body(body, span)?
      } else {
        Expression {
          kind: this.for_loop(bindings, body, span)?,
          span,
        }
      };

      Ok((pattern, body))
    })?;

    Ok(ExpressionKind::For {
      body: body.into(),
      list: list.into(),
      pattern,
    })
  }

  pub(super) fn lambda(
    &mut self,
    name: &str,
    parameters: &[Datum],
    body: &[Datum],
    span: Span,
  ) -> Result<Lambda> {
    self.isolate(self.scope, |this| {
      this.functions.push(Vec::new());

      let mut names = Names::new();

      for datum in parameters {
        match &datum.kind {
          DatumKind::Pair {
            key: Key::Symbol(name),
            label,
            ..
          } => names.push((name.as_str().into(), *label)),
          _ => Self::names(datum, &mut names)?,
        }
      }

      let variables = this.create(names, false)?;

      this.scopes.push(variables);

      let mut positional = Vec::new();

      let mut rest = None;

      let mut labels = Vec::new();

      for datum in parameters {
        match &datum.kind {
          DatumKind::Pair {
            key: Key::Symbol(name),
            value,
            ..
          } => {
            let default = value.as_deref().map(|value| this.expression(value));

            let variable =
              this.scopes.last().unwrap()[&name.as_str().into()].clone();

            if let Some(symbol) = variable.symbol.get() {
              this.index.symbols[symbol].kind = SymbolKind::Label;
            }

            labels.push(LabelParameter {
              default,
              name: this.environment.intern(name),
              variable,
            });
          }
          DatumKind::Spread(datum) if rest.is_none() && labels.is_empty() => {
            rest = Some(this.pattern(datum)?);
          }
          _ if rest.is_none() && labels.is_empty() => {
            positional.push(this.pattern(datum)?);
          }
          _ => {
            return Self::fail(CompileErrorKind::ParameterOrder, datum.span);
          }
        }
      }

      let body = this.body(body, span)?;

      Ok(Lambda {
        body: body.into(),
        captures: this.functions.pop().unwrap(),
        labels,
        name: name.into(),
        names: Vec::new(),
        positional,
        rest,
      })
    })
  }

  fn let_form(
    &mut self,
    bindings: &[Datum],
    body: &[Datum],
    span: Span,
  ) -> Result<ExpressionKind> {
    self.isolate(self.scope, |this| {
      let bindings = bindings
        .chunks(2)
        .map(|binding| {
          let [name, value] = binding else {
            return Self::malformed(CoreForm::Let, binding[0].span);
          };

          let value = this.expression(value);

          let variables = this.variables(iter::once(name), false)?;

          this.scopes.push(variables);

          Ok((this.pattern(name)?, value))
        })
        .collect::<Result<Vec<(Pattern, Expression)>>>()?;

      let body = this.body(body, span)?;

      Ok(ExpressionKind::Let {
        bindings,
        body: body.into(),
      })
    })
  }

  fn local(&mut self, items: &[Datum], span: Span) -> Result<Expression> {
    let (target, value) =
      self.isolate(span, |this| this.definition(items, span))?;

    let names = Self::target_names(target)?;

    let scope = self.scopes.last().unwrap();

    for (name, _) in &names {
      scope[name].defined.set(true);
    }

    let pattern = if Self::is_function(target) {
      Pattern::Variable(scope[&names[0].0].clone())
    } else {
      self.pattern(target)?
    };

    Ok(Expression {
      kind: ExpressionKind::Bind {
        pattern,
        value: value.into(),
      },
      span,
    })
  }

  fn named_let(
    &mut self,
    (name, name_span): (&Name, Span),
    bindings: &[Datum],
    body: &[Datum],
    span: Span,
  ) -> Result<ExpressionKind> {
    let mut parameters = Vec::new();

    let mut arguments = Vec::new();

    for binding in bindings.chunks(2) {
      let [name, value] = binding else {
        return Self::malformed(CoreForm::Let, binding[0].span);
      };

      parameters.push(name.clone());

      arguments.push(self.expression(value));
    }

    let variables = self.create(vec![(name.clone(), name_span)], true)?;

    let variable = variables[name].clone();

    if let Some(symbol) = variable.symbol.get() {
      self.index.symbols[symbol].kind = SymbolKind::Function;
    }

    let lambda = self.scoped(variables, |this| {
      this.lambda(&name.text, &parameters, body, span)
    })?;

    Ok(ExpressionKind::Loop(NamedLoop::new(
      arguments, lambda, variable,
    )))
  }

  fn try_form(
    &mut self,
    items: &[Datum],
    span: Span,
  ) -> Result<ExpressionKind> {
    let clause = |datum: &Datum, name: &str| match &datum.kind {
      DatumKind::Form(items) => match items.split_first() {
        Some((head, items)) if head.kind == DatumKind::Symbol(name.into()) => {
          Some(items.to_vec())
        }
        _ => None,
      },
      _ => None,
    };

    let finally = items.last().and_then(|datum| clause(datum, "finally"));

    let items = &items[..items.len() - usize::from(finally.is_some())];

    let catch = items.last().and_then(|datum| clause(datum, "catch"));

    let items = &items[..items.len() - usize::from(catch.is_some())];

    if finally.is_none() && catch.is_none() {
      return Self::malformed(CoreForm::Try, span);
    }

    Ok(ExpressionKind::Try {
      body: self.body(items, span)?.into(),
      catch: catch
        .map(|arms| self.arms(&arms, CoreForm::Try, span))
        .transpose()?
        .unwrap_or_default(),
      finally: finally
        .map(|body| self.body(&body, span).map(Box::new))
        .transpose()?,
    })
  }
}
