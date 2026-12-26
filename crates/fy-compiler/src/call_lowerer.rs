use super::*;

pub(crate) struct CallLowerer<'r, 'a, E: Environment> {
  lowerer: &'r mut Lowerer<'a, E>,
}

impl<'r, 'a, E: Environment> CallLowerer<'r, 'a, E> {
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

    if !plain || !self.lowerer.resolver.is_builtin(name) {
      return None;
    }

    if let Some(operator) = Operator::from_name(&name.text)
      && (arguments.len() == 2 || arguments.len() > 2 && operator.is_variadic())
    {
      self.lowerer.resolver.occurrence(name, function.span, false);

      return Some(match arguments {
        [left, right] => ExpressionKind::Binary {
          left: self.lowerer.expression(left).into(),
          operator,
          right: self.lowerer.expression(right).into(),
        },
        _ => ExpressionKind::Fold {
          arguments: self.lowerer.expressions(arguments),
          operator,
        },
      });
    }

    let intrinsic = Intrinsic::from_name(&name.text)
      .filter(|intrinsic| arguments.len() == intrinsic.arity())?;

    self.lowerer.resolver.occurrence(name, function.span, false);

    Some(ExpressionKind::Intrinsic {
      arguments: self.lowerer.expressions(arguments),
      intrinsic,
    })
  }

  pub(crate) fn call(&mut self, items: &[Datum]) -> Result<ExpressionKind> {
    let (function, arguments) = items.split_first().unwrap();

    if let Some(kind) = self.builtin_call(function, arguments) {
      return Ok(kind);
    }

    if let DatumKind::Path { fields, object } = &function.kind {
      let (object, fields) =
        self.lowerer.path(object, fields, function.span)?;

      let Some((name, fields)) = fields.split_last() else {
        return Ok(ExpressionKind::Call {
          arguments: self.lowerer.arguments(arguments)?,
          function: object.into(),
        });
      };

      let object = self.lowerer.accesses(object, fields, function.span);

      return Ok(ExpressionKind::Invoke {
        arguments: self.lowerer.arguments(arguments)?,
        name: self.lowerer.resolver.environment.intern(name),
        object: object.into(),
      });
    }

    if matches!(function.kind, DatumKind::List(_) | DatumKind::Map(_)) {
      return Err(CompileError::new(
        CompileErrorKind::NotCallable,
        function.span,
      ));
    }

    Ok(ExpressionKind::Call {
      function: self.lowerer.expression(function).into(),
      arguments: self.lowerer.arguments(arguments)?,
    })
  }

  pub(crate) fn new(lowerer: &'r mut Lowerer<'a, E>) -> Self {
    Self { lowerer }
  }
}
