use super::*;

pub(crate) struct SetForm;

impl SetForm {
  pub(crate) fn assign<E: Environment>(
    lowerer: &mut Lowerer<'_, E>,
    target: &Datum,
    value: Expression,
    usage: &'static str,
  ) -> Result<ExpressionKind> {
    match &target.kind {
      DatumKind::Path { fields, object } => {
        let (object, fields) = lowerer.path(object, fields, target.span)?;

        let Some((name, fields)) = fields.split_last() else {
          return Err(CompileError::new(
            CompileErrorKind::NotAssignable {
              name: Self::path_name(target),
            },
            target.span,
          ));
        };

        let object = lowerer.accesses(object, fields, target.span);

        Ok(ExpressionKind::AssignField {
          name: lowerer.resolver.environment.intern(name),
          object: object.into(),
          value: value.into(),
        })
      }
      DatumKind::Symbol(name) => {
        lowerer.resolver.occurrence(name, target.span, false);
        match lowerer.resolver.lookup(name) {
          Some(Reference::Binding(Binding::Global {
            assignable: true,
            index,
          })) => Ok(ExpressionKind::AssignGlobal {
            index,
            value: value.into(),
          }),
          Some(Reference::Binding(_)) => Err(CompileError::new(
            CompileErrorKind::NotAssignable {
              name: name.to_string(),
            },
            target.span,
          )),
          Some(Reference::Variable(variable)) if !variable.assignable.get() => {
            Err(CompileError::new(
              CompileErrorKind::NotAssignable {
                name: name.to_string(),
              },
              target.span,
            ))
          }
          Some(Reference::Variable(variable)) => {
            lowerer.resolver.capture(&variable, target.span)?;

            variable.assigned.set(true);

            Ok(ExpressionKind::Assign {
              value: value.into(),
              variable,
            })
          }
          None => Err(CompileError::new(
            lowerer.resolver.undefined(name, target.span),
            target.span,
          )),
        }
      }
      _ => Err(CompileError::new(
        CompileErrorKind::Malformed { usage },
        target.span,
      )),
    }
  }

  fn path_name(datum: &Datum) -> String {
    match &datum.kind {
      DatumKind::Path { fields, object } => {
        format!("{}.{}", Self::path_name(object), fields.join("."))
      }
      DatumKind::Symbol(name) => name.to_string(),
      _ => "(...)".into(),
    }
  }
}

impl Form for SetForm {
  const NAME: &'static str = "set!";
  const USAGE: &'static str = "(set! name value)";

  fn lower<E: Environment>(
    lowerer: &mut Lowerer<'_, E>,
    items: &[Datum],
    span: Span,
  ) -> Result<ExpressionKind> {
    let [target, value] = items else {
      return Self::malformed(span);
    };

    let value = lowerer.expression(value);

    Self::assign(lowerer, target, value, Self::USAGE)
  }
}
