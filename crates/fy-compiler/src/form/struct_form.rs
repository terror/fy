use super::*;

pub(crate) struct StructForm;

impl StructForm {
  fn declare_structure<E: Environment>(
    analyzer: &mut Analyzer<'_, E>,
    items: &[Datum],
    signature: Span,
    declared: &mut BTreeSet<Name>,
  ) -> Result<(Name, Span)> {
    let (name, span, structure) = Self::structure(analyzer, items, signature)?;

    claim(declared, &name, span)?;

    let index = analyzer.resolver.environment.add_structure(structure);

    analyzer
      .resolver
      .namespace
      .bindings
      .insert(name.clone(), Binding::Structure(index));

    analyzer.resolver.symbol_global(
      &name,
      span,
      SymbolKind::Structure,
      Some(signature),
    );

    let predicate = name.append("?");

    if let Some(symbol) = analyzer.resolver.globals.get(&name) {
      analyzer.resolver.globals.insert(predicate.clone(), *symbol);
    }

    Ok((predicate, span))
  }

  fn predicate<E: Environment>(
    analyzer: &mut Analyzer<'_, E>,
    name: &Name,
    structure: StructureId,
    span: Span,
  ) -> Expression {
    let predicate = name.append("?");

    analyzer.pending.remove(&predicate);

    let Binding::Global { index, .. } =
      analyzer.resolver.namespace.bindings[&predicate]
    else {
      unreachable!("predicates are declared with their structs");
    };

    let value = Variable::new(
      analyzer.resolver.environment.intern("value"),
      analyzer.resolver.functions.len(),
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

  fn structure<E: Environment>(
    analyzer: &mut Analyzer<'_, E>,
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
      return Self::malformed(span);
    };

    if !is_capitalized(&name.text) {
      return Err(CompileError::new(CompileErrorKind::StructName, *name_span));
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
          return Err(CompileError::new(
            CompileErrorKind::ParameterOrder,
            item.span,
          ));
        }
        _ => return Self::malformed(item.span),
      };

      if is_capitalized(field) {
        return Err(CompileError::new(CompileErrorKind::Capitalized, span));
      }

      if matches!(field.as_str(), "_" | "else") {
        return Err(CompileError::new(
          CompileErrorKind::Reserved {
            word: field.clone(),
          },
          span,
        ));
      }

      let index = analyzer.resolver.environment.intern(field);

      if fields.iter().any(|field| *field == index) {
        return Err(CompileError::new(
          CompileErrorKind::Duplicate {
            name: field.clone(),
          },
          span,
        ));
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
}

impl Form for StructForm {
  const NAME: &'static str = "struct";
  const PLACEMENT: Placement = Placement::Top;
  const USAGE: &'static str = "(struct Name field ...)";

  fn analyze<E: Environment>(
    analyzer: &mut Analyzer<'_, E>,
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
      return Self::malformed(span);
    };

    let Some(Binding::Structure(index)) =
      analyzer.resolver.namespace.bindings.get(name).cloned()
    else {
      return Ok(ExpressionKind::Constant(Literal::Nil));
    };

    let mut constructor =
      FnForm::lambda(analyzer, &name.text, fields, &[], span)?;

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
      analyzer.resolver.index.symbols[symbol].kind = SymbolKind::Field;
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

    let predicate = Self::predicate(analyzer, name, index, span);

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

  fn declare<E: Environment>(
    analyzer: &mut Analyzer<'_, E>,
    items: &[Datum],
    span: Span,
    declared: &mut BTreeSet<Name>,
  ) -> Result {
    let (name, span) =
      Self::declare_structure(analyzer, items, span, declared)?;

    claim(declared, &name, span)?;

    analyzer.declare_global(name);

    Ok(())
  }
}
