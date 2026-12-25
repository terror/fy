use super::*;

impl<E: Environment> Analyzer<'_, E> {
  pub(super) fn arguments(
    &mut self,
    data: &[Datum],
  ) -> Result<Vec<(Argument, Expression)>> {
    data
      .iter()
      .map(|datum| match &datum.kind {
        DatumKind::Pair { key, label, value } => {
          let Key::Symbol(name) = key else {
            return Self::fail(
              CompileErrorKind::Unexpected { text: ":" },
              *label,
            );
          };

          let value = self.label_value(name, *label, value.as_deref())?;

          let name = self.resolver.environment.intern(&name.text);

          Ok((Argument::Label(name), value))
        }
        DatumKind::Spread(datum) => {
          Ok((Argument::Spread, self.expression(datum)))
        }
        _ => Ok((Argument::Positional, self.expression(datum))),
      })
      .collect()
  }

  fn builtin_call(
    &mut self,
    function: &Datum,
    arguments: &[Datum],
  ) -> Option<ExpressionKind> {
    let DatumKind::Symbol(name) = &function.kind else {
      return None;
    };

    let plain = !arguments.iter().any(|datum| {
      matches!(datum.kind, DatumKind::Pair { .. } | DatumKind::Spread(_))
    });

    if !plain || !self.resolver.is_builtin(name) {
      return None;
    }

    if let Some(operator) = Operator::from_name(&name.text)
      && (arguments.len() == 2 || arguments.len() > 2 && operator.is_variadic())
    {
      self.resolver.occurrence(name, function.span, false);

      return Some(match arguments {
        [left, right] => ExpressionKind::Binary {
          left: self.expression(left).into(),
          operator,
          right: self.expression(right).into(),
        },
        _ => ExpressionKind::Fold {
          arguments: self.expressions(arguments),
          operator,
        },
      });
    }

    let intrinsic = Intrinsic::from_name(&name.text)
      .filter(|intrinsic| arguments.len() == intrinsic.arity())?;

    self.resolver.occurrence(name, function.span, false);

    Some(ExpressionKind::Intrinsic {
      arguments: self.expressions(arguments),
      intrinsic,
    })
  }

  pub(super) fn call(&mut self, items: &[Datum]) -> Result<ExpressionKind> {
    let (function, arguments) = items.split_first().unwrap();

    if let Some(kind) = self.builtin_call(function, arguments) {
      return Ok(kind);
    }

    if let DatumKind::Path { fields, object } = &function.kind {
      let (object, fields) = self.path(object, fields, function.span)?;

      let Some((name, fields)) = fields.split_last() else {
        return Ok(ExpressionKind::Call {
          arguments: self.arguments(arguments)?,
          function: object.into(),
        });
      };

      let object = self.accesses(object, fields, function.span);

      return Ok(ExpressionKind::Invoke {
        arguments: self.arguments(arguments)?,
        name: self.resolver.environment.intern(name),
        object: object.into(),
      });
    }

    if matches!(function.kind, DatumKind::List(_) | DatumKind::Map(_)) {
      return Self::fail(CompileErrorKind::NotCallable, function.span);
    }

    Ok(ExpressionKind::Call {
      function: self.expression(function).into(),
      arguments: self.arguments(arguments)?,
    })
  }

  pub(super) fn distinct_keys(data: &[Datum]) -> Result {
    let mut keys = BTreeSet::new();

    for datum in data {
      if let DatumKind::Pair { key, label, .. } = &datum.kind
        && !keys.insert(key.normalize())
      {
        return Self::fail(CompileErrorKind::DuplicateKey, *label);
      }
    }

    Ok(())
  }

  pub(super) fn entries(
    &mut self,
    data: &[Datum],
    misplaced: CompileErrorKind,
  ) -> Result<Vec<(Option<Literal>, Expression)>> {
    Self::distinct_keys(data)?;

    if let Some(datum) = data.iter().find(|datum| {
      !matches!(datum.kind, DatumKind::Pair { .. } | DatumKind::Spread(_))
    }) {
      return Self::fail(misplaced, datum.span);
    }

    data
      .iter()
      .map(|datum| match &datum.kind {
        DatumKind::Pair { key, label, value } => {
          let value = match key {
            Key::Symbol(name) => {
              self.label_value(name, *label, value.as_deref())?
            }
            _ => self.expression(value.as_deref().unwrap()),
          };

          Ok((Some(Self::key(key)), value))
        }
        DatumKind::Spread(datum) => Ok((None, self.expression(datum))),
        _ => unreachable!("entries are pairs or spreads"),
      })
      .collect()
  }

  pub(super) fn label_value(
    &mut self,
    name: &Name,
    label: Span,
    value: Option<&Datum>,
  ) -> Result<Expression> {
    if let Some(value) = value {
      Ok(self.expression(value))
    } else {
      self.resolver.occurrence(name, label, true);

      Ok(Expression {
        kind: self.symbol(name, label)?,
        span: label,
      })
    }
  }
}
