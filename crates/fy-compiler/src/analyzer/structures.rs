use super::*;

impl<E: Environment> Analyzer<'_, E> {
  pub(super) fn declare_structure(
    &mut self,
    items: &[Datum],
    signature: Span,
    declared: &mut BTreeSet<Name>,
  ) -> Result<(Name, Span)> {
    let (name, span, structure) = self.structure(items, signature)?;

    Self::claim(declared, &name, span)?;

    let index = self.resolver.environment.add_structure(structure);

    self
      .resolver
      .namespace
      .bindings
      .insert(name.clone(), Binding::Structure(index));

    self.resolver.symbol_global(
      &name,
      span,
      SymbolKind::Structure,
      Some(signature),
    );

    let predicate = name.append("?");

    if let Some(symbol) = self.resolver.globals.get(&name) {
      self.resolver.globals.insert(predicate.clone(), *symbol);
    }

    Ok((predicate, span))
  }

  fn predicate(
    &mut self,
    name: &Name,
    structure: StructureId,
    span: Span,
  ) -> Expression {
    let predicate = name.append("?");

    self.pending.remove(&predicate);

    let Binding::Global { index, .. } =
      self.resolver.namespace.bindings[&predicate]
    else {
      unreachable!("predicates are declared with their structs");
    };

    let value = Variable::new(
      self.resolver.environment.intern("value"),
      self.resolver.functions.len(),
      false,
    );

    let test = Expression {
      kind: ExpressionKind::Test {
        structure,
        value: Expression {
          kind: ExpressionKind::Variable(value.clone()),
          span,
        }
        .into(),
      },
      span,
    };

    let predicate = Expression {
      kind: ExpressionKind::Lambda(Lambda {
        body: test.into(),
        captures: Vec::new(),
        labels: Vec::new(),
        name: predicate.text,
        names: Vec::new(),
        positional: vec![Pattern::Variable(value)],
        rest: None,
      }),
      span,
    };

    Expression {
      kind: ExpressionKind::Define {
        index,
        once: false,
        value: predicate.into(),
      },
      span,
    }
  }

  fn structure(
    &mut self,
    items: &[Datum],
    span: Span,
  ) -> Result<(Name, Span, Structure)> {
    let Some((
      Datum {
        kind: DatumKind::Symbol(name),
        span: name_span,
      },
      items,
    )) = items.split_first()
    else {
      return Self::malformed(CoreForm::Struct, span);
    };

    if !is_capitalized(&name.text) {
      return Self::fail(CompileErrorKind::StructName, *name_span);
    }

    let mut fields = Table::default();

    let mut positional = 0;

    for item in items {
      let (field, span) = match &item.kind {
        DatumKind::Pair {
          key: Key::Symbol(field),
          label,
          ..
        } => (&field.text, *label),
        DatumKind::Symbol(field) if positional == fields.len() => {
          positional += 1;
          (&field.text, item.span)
        }
        DatumKind::Symbol(_) => {
          return Self::fail(CompileErrorKind::ParameterOrder, item.span);
        }
        _ => return Self::malformed(CoreForm::Struct, item.span),
      };

      if is_capitalized(field) {
        return Self::fail(CompileErrorKind::Capitalized, span);
      }

      if matches!(field.as_str(), "_" | "else") {
        return Self::fail(
          CompileErrorKind::Reserved {
            word: field.clone(),
          },
          span,
        );
      }

      let index = self.resolver.environment.intern(field);

      if fields.iter().any(|field| *field == index) {
        return Self::fail(
          CompileErrorKind::Duplicate {
            name: field.clone(),
          },
          span,
        );
      }

      fields.push(index);
    }

    Ok((
      name.clone(),
      *name_span,
      Structure {
        constructor: None,
        fields,
        name: name.to_string(),
        positional,
      },
    ))
  }

  pub(super) fn structure_definition(
    &mut self,
    items: &[Datum],
    span: Span,
  ) -> Result<ExpressionKind> {
    let [
      Datum {
        kind: DatumKind::Symbol(name),
        ..
      },
      fields @ ..,
    ] = items
    else {
      return Self::malformed(CoreForm::Struct, span);
    };

    let Some(Binding::Structure(index)) =
      self.resolver.namespace.bindings.get(name).cloned()
    else {
      return Ok(ExpressionKind::Constant(Literal::Nil));
    };

    let mut constructor = self.lambda(&name.text, fields, &[], span)?;

    let variables = constructor
      .positional
      .iter()
      .flat_map(Pattern::variables)
      .chain(
        constructor
          .labels
          .iter()
          .map(|label| label.variable.clone()),
      )
      .collect::<Vec<Rc<Variable>>>();

    for symbol in variables
      .iter()
      .filter_map(|variable| variable.symbol.get())
    {
      self.resolver.index.symbols[symbol].kind = SymbolKind::Field;
    }

    constructor.names = variables[..constructor.positional.len()]
      .iter()
      .map(|variable| variable.name)
      .collect();

    constructor.body = Expression {
      kind: ExpressionKind::Instance {
        fields: variables
          .into_iter()
          .map(|variable| Expression {
            kind: ExpressionKind::Variable(variable),
            span,
          })
          .collect(),
        structure: index,
      },
      span,
    }
    .into();

    let predicate = self.predicate(name, index, span);

    Ok(ExpressionKind::Block {
      expressions: vec![
        Expression {
          kind: ExpressionKind::Structure {
            constructor,
            structure: index,
          },
          span,
        },
        predicate,
      ],
      variables: Vec::new(),
    })
  }
}
