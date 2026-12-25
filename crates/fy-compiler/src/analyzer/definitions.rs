use super::*;

impl<E: Environment> Analyzer<'_, E> {
  pub(super) fn claim(
    declared: &mut BTreeSet<Name>,
    name: &Name,
    span: Span,
  ) -> Result {
    if declared.insert(name.clone()) {
      Ok(())
    } else {
      Self::fail(
        CompileErrorKind::Duplicate {
          name: name.to_string(),
        },
        span,
      )
    }
  }

  pub(super) fn declare(
    &mut self,
    datum: &Datum,
    declared: &mut BTreeSet<Name>,
  ) -> Result {
    let Some((form, items)) = self.core(datum) else {
      return Ok(());
    };

    let names = match (form, items) {
      (CoreForm::Define | CoreForm::DefineOnce, [target, ..]) => {
        Self::target_names(target)?
      }
      (CoreForm::Struct, items) => {
        let (name, span, structure) = self.structure(items, datum.span)?;

        Self::claim(declared, &name, span)?;

        let index = self.environment.add_structure(structure);

        self
          .namespace
          .bindings
          .insert(name.clone(), Binding::Structure(index));

        self.symbol_global(
          &name,
          span,
          SymbolKind::Structure,
          Some(datum.span),
        );

        let predicate = name.append("?");

        if let Some(symbol) = self.globals.get(&name) {
          self.globals.insert(predicate.clone(), *symbol);
        }

        vec![(predicate, span)]
      }
      _ => return Ok(()),
    };

    let signature = items
      .first()
      .filter(|target| Self::is_function(target))
      .map(|target| target.span);

    for (name, span) in names {
      Self::claim(declared, &name, span)?;

      if form != CoreForm::Struct {
        self.symbol_global(
          &name,
          span,
          if signature.is_some() {
            SymbolKind::Function
          } else {
            SymbolKind::Variable
          },
          signature,
        );
      }

      let index = match self.namespace.bindings.get(&name) {
        Some(Binding::Global {
          assignable: true,
          index,
        }) => *index,
        _ => self.environment.global(&name.text),
      };

      if !self.environment.is_defined(index) {
        self.pending.insert(name.clone());
      }

      self.namespace.bindings.insert(
        name,
        Binding::Global {
          assignable: true,
          index,
        },
      );
    }

    Ok(())
  }

  pub(super) fn define(
    &mut self,
    items: &[Datum],
    once: bool,
    span: Span,
  ) -> Result<ExpressionKind> {
    let (target, value) = self.definition(items, span)?;

    let names = Self::target_names(target)?;

    let globals = names
      .iter()
      .map(|(name, _)| match self.namespace.bindings.get(name)? {
        Binding::Global { index, .. } => Some(*index),
        Binding::Host
        | Binding::Macro(_)
        | Binding::Module(_)
        | Binding::Structure(_) => None,
      })
      .collect::<Option<Vec<GlobalId>>>();

    let Some(globals) = globals else {
      return Ok(ExpressionKind::Constant(Literal::Nil));
    };

    self.defined.extend(&globals);

    for (name, _) in &names {
      self.pending.remove(name);
    }

    if matches!(target.kind, DatumKind::Symbol(_)) || Self::is_function(target)
    {
      return Ok(ExpressionKind::Define {
        index: globals[0],
        once,
        value: value.into(),
      });
    }

    if once {
      return Self::malformed(CoreForm::DefineOnce, span);
    }

    let symbols = self.index.symbols.next();

    let variables = self.create(names.clone(), false)?;

    self.index.symbols.truncate(symbols);

    for (name, variable) in &variables {
      variable.symbol.set(self.globals.get(name).copied());
    }

    let pattern =
      self.scoped(variables.clone(), |this| this.pattern(target))?;

    let expressions = names
      .iter()
      .zip(globals)
      .map(|((name, span), index)| Expression {
        kind: ExpressionKind::Define {
          index,
          once: false,
          value: Expression {
            kind: ExpressionKind::Variable(variables[name].clone()),
            span: *span,
          }
          .into(),
        },
        span: *span,
      })
      .collect::<Vec<Expression>>();

    Ok(ExpressionKind::Let {
      bindings: vec![(pattern, value)],
      body: Expression {
        kind: ExpressionKind::Block {
          expressions,
          variables: Vec::new(),
        },
        span,
      }
      .into(),
    })
  }

  pub(super) fn definition<'d>(
    &mut self,
    items: &'d [Datum],
    span: Span,
  ) -> Result<(&'d Datum, Expression)> {
    let Some((target, rest)) = items.split_first() else {
      return Self::malformed(CoreForm::Define, span);
    };

    if let DatumKind::Form(head) = &target.kind
      && Self::is_function(target)
    {
      let DatumKind::Symbol(name) = &head[0].kind else {
        unreachable!("functions are named by symbols");
      };

      let lambda = self.lambda(&name.text, &head[1..], rest, span)?;

      return Ok((
        target,
        Expression {
          kind: ExpressionKind::Lambda(lambda),
          span,
        },
      ));
    }

    let [value] = rest else {
      return Self::malformed(CoreForm::Define, span);
    };

    let mut value = self.expression(value);

    if let (DatumKind::Symbol(name), ExpressionKind::Lambda(lambda)) =
      (&target.kind, &mut value.kind)
    {
      lambda.name.clone_from(&name.text);
    }

    Ok((target, value))
  }

  pub(super) fn export(&mut self, items: &[Datum]) -> Result<ExpressionKind> {
    for datum in items {
      let DatumKind::Symbol(name) = &datum.kind else {
        return Self::malformed(CoreForm::Export, datum.span);
      };

      let Some(binding) = self.namespace.bindings.get(name) else {
        return Self::fail(self.undefined(name), datum.span);
      };

      let predicate = matches!(binding, Binding::Structure(_))
        .then(|| name.append("?"))
        .filter(|name| self.namespace.bindings.contains_key(name));

      self.occurrence(name, datum.span, false);

      self.namespace.exports.insert(name.clone());
      self.namespace.exports.extend(predicate);
    }

    Ok(ExpressionKind::Constant(Literal::Nil))
  }

  pub(super) fn exported(
    &mut self,
    module: &str,
    name: &str,
    span: Span,
  ) -> Result<Binding> {
    let namespace = self.environment.import(module).unwrap_or_default();

    if namespace.exports.contains(&name.into()) {
      Ok(Self::imported(&namespace.bindings[&name.into()]))
    } else {
      Self::fail(Self::not_exported(module, name, &namespace), span)
    }
  }

  pub(super) fn import(
    &mut self,
    items: &[Datum],
    span: Span,
  ) -> Result<Vec<Import>> {
    let malformed = |span| {
      Self::error(
        CompileErrorKind::Malformed {
          usage: CoreForm::Import.usage(),
        },
        span,
      )
    };

    let Some((
      Datum {
        kind: DatumKind::Symbol(path),
        span: path_span,
      },
      options,
    )) = items.split_first()
    else {
      return Err(malformed(span));
    };

    let mut name = Name {
      marks: path.marks.clone(),
      text: path.text.rsplit('/').next().unwrap().into(),
    };

    let path = &path.text;

    let mut only = None;

    for option in options {
      match &option.kind {
        DatumKind::Pair {
          key: Key::Symbol(key),
          value: Some(value),
          ..
        } => match (key.text.as_str(), &value.kind) {
          ("as", DatumKind::Symbol(alias)) => name.clone_from(alias),
          ("only", DatumKind::List(names)) => only = Some(names),
          _ => return Err(malformed(option.span)),
        },
        _ => return Err(malformed(option.span)),
      }
    }

    if let Some(host) = path.strip_prefix("host/") {
      if only.is_some() {
        return Err(malformed(span));
      }

      let binding = Binding::Global {
        assignable: false,
        index: self.environment.host(host),
      };

      return Ok(vec![((name, *path_span), binding, SymbolKind::Variable)]);
    }

    let namespace = match self.environment.import(path) {
      Ok(namespace) => Some(namespace),
      Err(failure) => {
        self.failures.push((*path_span, failure));
        None
      }
    };

    let Some(only) = only else {
      return Ok(vec![(
        (name, *path_span),
        Binding::Module(path.clone()),
        SymbolKind::Module { path: path.clone() },
      )]);
    };

    only
      .iter()
      .map(|datum| {
        let DatumKind::Symbol(name) = &datum.kind else {
          return Err(malformed(datum.span));
        };

        let binding = match &namespace {
          Some(namespace)
            if namespace.exports.contains(&name.text.as_str().into()) =>
          {
            Self::imported(&namespace.bindings[&name.text.as_str().into()])
          }
          Some(namespace) => {
            return Err(Self::error(
              Self::not_exported(path, &name.text, namespace),
              datum.span,
            ));
          }
          None => Binding::Global {
            assignable: false,
            index: self.environment.global(&name.text),
          },
        };

        Ok((
          (name.clone(), datum.span),
          binding,
          SymbolKind::Imported {
            module: path.clone(),
          },
        ))
      })
      .collect()
  }

  pub(super) fn imported(binding: &Binding) -> Binding {
    match binding {
      Binding::Global { index, .. } => Binding::Global {
        assignable: false,
        index: *index,
      },
      binding => binding.clone(),
    }
  }

  pub(super) fn is_function(target: &Datum) -> bool {
    matches!(
      &target.kind,
      DatumKind::Form(items) if matches!(
        items.first(),
        Some(Datum { kind: DatumKind::Symbol(name), .. })
          if !Self::is_capitalized(&name.text)
      )
    )
  }

  fn not_exported(
    module: &str,
    name: &str,
    namespace: &Namespace,
  ) -> CompileErrorKind {
    CompileErrorKind::NotExported {
      module: module.into(),
      name: name.into(),
      suggestion: Suggestion::closest(
        name,
        namespace.exports.iter().map(Name::to_string),
      ),
    }
  }

  pub(super) fn record(&mut self, datum: &Datum, expression: &Expression) {
    let ExpressionKind::Define {
      index,
      once: false,
      value,
    } = &expression.kind
    else {
      return;
    };

    if self.transformers.is_empty()
      || !matches!(
        &value.kind,
        ExpressionKind::Lambda(lambda) if lambda.captures.is_empty()
      )
    {
      return;
    }

    let Some((_, [target, ..])) = self.core(datum) else {
      return;
    };

    let Ok(names) = Self::target_names(target) else {
      return;
    };

    self
      .definitions
      .extend(names.into_iter().map(|(name, _)| Definition {
        datum: datum.clone(),
        index: *index,
        name,
        transformers: self.transformers.clone(),
      }));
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

    if !Self::is_capitalized(&name.text) {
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

      if Self::is_capitalized(field) {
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

      let index = self.environment.intern(field);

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
      self.namespace.bindings.get(name).cloned()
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
      self.index.symbols[symbol].kind = SymbolKind::Field;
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

    let predicate = name.append("?");

    self.pending.remove(&predicate);

    let Binding::Global { index: global, .. } =
      self.namespace.bindings[&predicate]
    else {
      unreachable!("predicates are declared with their structs");
    };

    let value = Variable::new(
      self.environment.intern("value"),
      self.functions.len(),
      false,
    );

    let test = Expression {
      kind: ExpressionKind::Test {
        structure: index,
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

    Ok(ExpressionKind::Block {
      expressions: vec![
        Expression {
          kind: ExpressionKind::Structure {
            constructor,
            structure: index,
          },
          span,
        },
        Expression {
          kind: ExpressionKind::Define {
            index: global,
            once: false,
            value: predicate.into(),
          },
          span,
        },
      ],
      variables: Vec::new(),
    })
  }

  pub(super) fn target_names(target: &Datum) -> Result<Names> {
    if let DatumKind::Form(items) = &target.kind
      && Self::is_function(target)
    {
      let mut names = Names::new();

      Self::names(&items[0], &mut names)?;

      if names.is_empty() {
        return Self::fail(
          CompileErrorKind::Reserved { word: "_".into() },
          items[0].span,
        );
      }

      return Ok(names);
    }

    if let DatumKind::Symbol(name) = &target.kind
      && Self::is_capitalized(&name.text)
    {
      return Self::fail(CompileErrorKind::Capitalized, target.span);
    }

    let mut names = Names::new();

    Self::names(target, &mut names)?;

    if matches!(target.kind, DatumKind::Symbol(_)) && names.is_empty() {
      return Self::fail(
        CompileErrorKind::Reserved { word: "_".into() },
        target.span,
      );
    }

    Ok(names)
  }
}
