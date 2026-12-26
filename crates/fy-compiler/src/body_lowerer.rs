use super::*;

pub(crate) struct BodyLowerer<'r, 'a, E: Environment> {
  lowerer: &'r mut Lowerer<'a, E>,
}

impl<'r, 'a, E: Environment> BodyLowerer<'r, 'a, E> {
  pub(crate) fn body(
    &mut self,
    data: &[Datum],
    span: Span,
  ) -> Result<Expression> {
    let expansion = self.lowerer.expander.expansion.clone();

    let statements =
      Unfolder::new(self.lowerer, Level::Body).unfold(Statement::sequence(
        data.iter().map(Cow::Borrowed).collect(),
        expansion.as_ref(),
      ));

    let names = self.body_names(&statements)?;

    let variables =
      self
        .lowerer
        .resolver
        .create(names, true, self.lowerer.scope)?;

    self.name_functions(&statements, &variables);

    let mut expressions =
      self.lowerer.scoped(variables.clone(), |lowerer| {
        statements
          .iter()
          .map(|Statement { datum, expansion }| {
            lowerer.expanding(expansion.clone(), |lowerer| {
              match lowerer.resolver.core(datum) {
                Some((CoreForm::Define, items)) => {
                  DefineForm::local(lowerer, items, datum.span)
                }
                _ => Ok(lowerer.expression(datum)),
              }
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

  fn body_names(&mut self, statements: &[Statement]) -> Result<Names> {
    let mut names = Names::new();

    for Statement { datum, expansion } in statements {
      self.lowerer.expanding(expansion.clone(), |lowerer| {
        match lowerer.resolver.core(datum) {
          Some((CoreForm::Define, [target, ..])) => {
            names.extend(target_names(target)?);
          }
          Some((form, _)) if form.placement() == Placement::Top => {
            return Err(CompileError::new(
              CompileErrorKind::TopLevel { form: form.name() },
              datum.span,
            ));
          }
          _ => {}
        }

        Ok(())
      })?;
    }

    Ok(names)
  }

  fn name_functions(
    &mut self,
    statements: &[Statement],
    variables: &BTreeMap<Name, Rc<Variable>>,
  ) {
    for Statement { datum, .. } in statements {
      if let Some((CoreForm::Define, [target, ..])) =
        self.lowerer.resolver.core(datum)
        && let DatumKind::Form(items) = &target.kind
        && is_function(target)
        && let DatumKind::Symbol(name) = &items[0].kind
        && let Some(symbol) = variables[name].symbol.get()
      {
        let symbol = &mut self.lowerer.resolver.index.symbols[symbol];
        symbol.kind = SymbolKind::Function;
        symbol.signature = Some(target.span);
      }
    }
  }

  pub(crate) fn new(lowerer: &'r mut Lowerer<'a, E>) -> Self {
    Self { lowerer }
  }
}
