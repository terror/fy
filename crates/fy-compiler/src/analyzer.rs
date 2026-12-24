use super::*;

type Result<T = (), E = CompileError> = std::result::Result<T, E>;

type Import = ((String, Span), Binding, SymbolKind);

type Names = Vec<(String, Span)>;

pub(crate) struct Analyzer<'a, E: Environment> {
  environment: &'a mut E,
  errors: Vec<CompileError>,
  failures: Vec<(Span, E::Error)>,
  functions: Vec<Vec<Rc<Variable>>>,
  globals: BTreeMap<String, SymbolId>,
  index: Index,
  namespace: Namespace,
  pending: BTreeSet<String>,
  scope: Span,
  scopes: Vec<BTreeMap<String, Rc<Variable>>>,
  tolerant: bool,
}

impl<'a, E: Environment> Analyzer<'a, E> {
  fn access(&mut self, name: &str, object: Expression) -> ExpressionKind {
    ExpressionKind::Access {
      name: self.environment.intern(name),
      object: object.into(),
    }
  }

  fn accesses(&mut self, object: Expression, fields: &[String]) -> Expression {
    fields.iter().fold(object, |object, name| {
      let span = object.span;

      Expression {
        kind: self.access(name, object),
        span,
      }
    })
  }

  pub(crate) fn analyze(
    mut self,
    module: &Module,
  ) -> (Lambda, Analysis<E::Error>) {
    let data = self.flatten(&module.data);

    let mut declared = BTreeSet::new();

    for datum in &data {
      if let Some((CoreForm::Import, items)) = self.core(datum) {
        match self.import(items, datum.span) {
          Ok(bindings) => {
            for ((name, span), binding, kind) in bindings {
              if declared.insert(name.clone()) {
                self.symbol_global(&name, span, kind, None);
                self.namespace.bindings.insert(name, binding);
              } else {
                self.errors.push(Self::error(
                  CompileErrorKind::Duplicate { name },
                  span,
                ));
              }
            }
          }
          Err(error) => self.errors.push(error),
        }

        if !self.tolerant && !self.failures.is_empty() {
          break;
        }
      }
    }

    let data = if self.tolerant || self.failures.is_empty() {
      data
    } else {
      Vec::new()
    };

    for datum in &data {
      if let Err(error) = self.declare(datum, &mut declared) {
        self.errors.push(error);
      }
    }

    self.functions.push(Vec::new());

    let mut expressions = Vec::new();

    for datum in &data {
      match self.statement(datum) {
        Ok(expression) => expressions.push(expression),
        Err(error) => self.errors.push(error),
      }

      self.functions.truncate(1);
      self.scopes.clear();
    }

    self
      .errors
      .sort_by_key(|error| (error.span.start, error.span.end));

    self.errors.dedup();

    self
      .index
      .occurrences
      .sort_by_key(|occurrence| (occurrence.span.start, occurrence.span.end));

    self.index.occurrences.dedup();

    for name in &self.namespace.exports {
      if let Some(symbol) = self.globals.get(name) {
        self.index.symbols[*symbol].exported = true;
      }
    }

    let span = Span::new(0, 0);

    let body = Expression {
      kind: ExpressionKind::Block {
        expressions,
        variables: Vec::new(),
      },
      span,
    };

    (
      Lambda {
        body: body.into(),
        captures: Vec::new(),
        labels: Vec::new(),
        name: String::new(),
        names: Vec::new(),
        positional: Vec::new(),
        rest: None,
      },
      Analysis {
        errors: self.errors,
        failures: self.failures,
        index: self.index,
        namespace: self.namespace,
      },
    )
  }

  fn arguments(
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

          Ok((Argument::Label(self.environment.intern(name)), value))
        }
        DatumKind::Spread(datum) => {
          Ok((Argument::Spread, self.expression(datum)))
        }
        _ => Ok((Argument::Positional, self.expression(datum))),
      })
      .collect()
  }

  fn arms(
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

        self.scope = datum.span;

        let variables = self.variables(iter::once(pattern.as_ref()), false)?;

        self.scopes.push(variables);

        let pattern = self.pattern(pattern)?;

        let result = self.expression(result);

        self.scopes.pop();

        Ok((pattern, result))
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
            CompileErrorKind::NotAssignable { name: name.clone() },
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
            CompileErrorKind::Undefined { name: name.clone() },
            target.span,
          ),
        }
      }
      _ => Self::malformed(form, target.span),
    }
  }

  fn binding(
    name: &str,
    binding: Binding,
    span: Span,
  ) -> Result<ExpressionKind> {
    match binding {
      Binding::Global { index, .. } => Ok(ExpressionKind::Global(index)),
      Binding::Host => {
        Self::fail(CompileErrorKind::HostValue { name: name.into() }, span)
      }
      Binding::Module(_) => {
        Self::fail(CompileErrorKind::ModuleValue { name: name.into() }, span)
      }
      Binding::Structure(index) => {
        Ok(ExpressionKind::Constant(Literal::Structure(index)))
      }
    }
  }

  fn body(&mut self, data: &[Datum], span: Span) -> Result<Expression> {
    let data = self.flatten(data);

    let mut names = Names::new();

    for datum in &data {
      match self.core(datum) {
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
    }

    let variables = self.create(names, true)?;

    for datum in &data {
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

    self.scopes.push(variables.clone());

    let mut expressions = data
      .iter()
      .map(|datum| match self.core(datum) {
        Some((CoreForm::Define, items)) => self.local(items, datum.span),
        _ => Ok(self.expression(datum)),
      })
      .collect::<Result<Vec<Expression>>>()?;

    self.scopes.pop();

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

  fn call(&mut self, items: &[Datum]) -> Result<ExpressionKind> {
    let (function, arguments) = items.split_first().unwrap();

    if let DatumKind::Symbol(name) = &function.kind
      && let Some(operator) = Operator::from_name(name)
      && let [left, right] = arguments
      && ![left, right].iter().any(|datum| {
        matches!(datum.kind, DatumKind::Pair { .. } | DatumKind::Spread(_))
      })
      && self.is_builtin(name)
    {
      self.occurrence(name, function.span, false);

      return Ok(ExpressionKind::Binary {
        left: self.expression(left).into(),
        operator,
        right: self.expression(right).into(),
      });
    }

    if let DatumKind::Symbol(name) = &function.kind
      && let Some(intrinsic) = Intrinsic::from_name(name)
      && arguments.len() == intrinsic.arity()
      && !arguments.iter().any(|datum| {
        matches!(datum.kind, DatumKind::Pair { .. } | DatumKind::Spread(_))
      })
      && self.is_builtin(name)
    {
      self.occurrence(name, function.span, false);

      return Ok(ExpressionKind::Intrinsic {
        arguments: self.expressions(arguments),
        intrinsic,
      });
    }

    if let DatumKind::Path { fields, object } = &function.kind {
      let (object, fields) = self.path(object, fields, function.span)?;

      let Some((name, fields)) = fields.split_last() else {
        return Ok(ExpressionKind::Call {
          arguments: self.arguments(arguments)?,
          function: object.into(),
        });
      };

      let object = self.accesses(object, fields);

      return Ok(ExpressionKind::Invoke {
        arguments: self.arguments(arguments)?,
        name: self.environment.intern(name),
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

  fn capture(&mut self, variable: &Rc<Variable>, span: Span) -> Result {
    variable.uses.update(|uses| uses + 1);

    if variable.function == self.functions.len() - 1 {
      return if variable.defined.get() {
        Ok(())
      } else {
        Self::fail(
          CompileErrorKind::UsedEarly {
            name: self.environment.name(variable.name).into(),
          },
          span,
        )
      };
    }

    variable.captured.set(true);

    if !variable.defined.get() {
      variable.early.set(true);
    }

    for captures in &mut self.functions[variable.function + 1..] {
      if !captures.iter().any(|capture| Rc::ptr_eq(capture, variable)) {
        captures.push(variable.clone());
      }
    }

    Ok(())
  }

  fn claim(declared: &mut BTreeSet<String>, name: &str, span: Span) -> Result {
    if declared.insert(name.into()) {
      Ok(())
    } else {
      Self::fail(CompileErrorKind::Duplicate { name: name.into() }, span)
    }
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

  fn core<'d>(&self, datum: &'d Datum) -> Option<(CoreForm, &'d [Datum])> {
    let DatumKind::Form(items) = &datum.kind else {
      return None;
    };

    let (head, items) = items.split_first()?;

    let DatumKind::Symbol(name) = &head.kind else {
      return None;
    };

    let form = CoreForm::from_name(name)?;

    self.lookup(name).is_none().then_some((form, items))
  }

  fn core_form(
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
      CoreForm::Macro => Self::fail(CompileErrorKind::Macro, span),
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

  fn create(
    &mut self,
    names: Names,
    hoisted: bool,
  ) -> Result<BTreeMap<String, Rc<Variable>>> {
    let mut variables = BTreeMap::new();

    let function = self.functions.len() - 1;

    for (name, span) in names {
      let variable =
        Variable::new(self.environment.intern(&name), function, hoisted);

      variable.symbol.set(Some(self.index.symbols.next()));

      self.index.symbols.push(Symbol {
        definition: Span::new(span.start, span.start + name.len()),
        exported: false,
        kind: SymbolKind::Variable,
        name: name.clone(),
        scope: Some(self.scope),
        signature: None,
      });

      if variables.insert(name.clone(), variable).is_some() {
        return Self::fail(CompileErrorKind::Duplicate { name }, span);
      }
    }

    Ok(variables)
  }

  fn declare(
    &mut self,
    datum: &Datum,
    declared: &mut BTreeSet<String>,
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

        self.globals.insert(format!("{name}?"), self.globals[&name]);

        vec![(format!("{name}?"), span)]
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
        _ => self.environment.global(&name),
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

  fn define(
    &mut self,
    items: &[Datum],
    once: bool,
    span: Span,
  ) -> Result<ExpressionKind> {
    let (target, value) = self.definition(items, span)?;

    let names = Self::target_names(target)?;

    let globals = names
      .iter()
      .map(|(name, _)| match self.namespace.bindings[name] {
        Binding::Global { index, .. } => index,
        _ => unreachable!("definitions are declared as globals"),
      })
      .collect::<Vec<GlobalId>>();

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

    self.scopes.push(variables.clone());

    let pattern = self.pattern(target)?;

    self.scopes.pop();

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

  fn definition<'d>(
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

      let lambda = self.lambda(name, &head[1..], rest, span)?;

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
      lambda.name.clone_from(name);
    }

    Ok((target, value))
  }

  fn entries(
    &mut self,
    data: &[Datum],
    form: CoreForm,
  ) -> Result<Vec<(Option<Literal>, Expression)>> {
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
        _ => Self::malformed(form, datum.span),
      })
      .collect()
  }

  fn error(kind: CompileErrorKind, span: Span) -> CompileError {
    CompileError { kind, span }
  }

  fn export(&mut self, items: &[Datum]) -> Result<ExpressionKind> {
    for datum in items {
      let DatumKind::Symbol(name) = &datum.kind else {
        return Self::malformed(CoreForm::Export, datum.span);
      };

      if !self.namespace.bindings.contains_key(name) {
        return Self::fail(
          CompileErrorKind::Undefined { name: name.clone() },
          datum.span,
        );
      }

      self.occurrence(name, datum.span, false);

      self.namespace.exports.insert(name.clone());
    }

    Ok(ExpressionKind::Constant(Literal::Nil))
  }

  fn exported(
    &mut self,
    module: &str,
    name: &str,
    span: Span,
  ) -> Result<Binding> {
    let namespace = self
      .environment
      .import(module)
      .ok()
      .filter(|namespace| namespace.exports.contains(name));

    match namespace {
      Some(namespace) => Ok(Self::imported(&namespace.bindings[name])),
      None => Self::fail(
        CompileErrorKind::NotExported {
          module: module.into(),
          name: name.into(),
        },
        span,
      ),
    }
  }

  fn expression(&mut self, datum: &Datum) -> Expression {
    let functions = self.functions.len();

    let scopes = self.scopes.len();

    let outer = mem::replace(&mut self.scope, datum.span);

    let kind = self.expression_kind(datum).unwrap_or_else(|error| {
      self.errors.push(error);
      self.functions.truncate(functions);
      self.scopes.truncate(scopes);
      ExpressionKind::Constant(Literal::Nil)
    });

    self.scope = outer;

    Expression {
      kind,
      span: datum.span,
    }
  }

  fn expression_kind(&mut self, datum: &Datum) -> Result<ExpressionKind> {
    let span = datum.span;

    let kind = match &datum.kind {
      DatumKind::Accessor(name) => ExpressionKind::Constant(Literal::Accessor(
        self.environment.intern(name),
      )),
      DatumKind::Arm { .. } => {
        return Self::fail(CompileErrorKind::Unexpected { text: "=>" }, span);
      }
      DatumKind::Boolean(value) => {
        ExpressionKind::Constant(Literal::Boolean(*value))
      }
      DatumKind::Ellipsis => {
        return Self::fail(CompileErrorKind::Unexpected { text: "..." }, span);
      }
      DatumKind::Float(value) => {
        ExpressionKind::Constant(Literal::Float(*value))
      }
      DatumKind::Form(items) => {
        if items.is_empty() {
          return Self::fail(CompileErrorKind::EmptyForm, span);
        }

        match self.core(datum) {
          Some((form, items)) => self.core_form(form, items, span)?,
          None => self.call(items)?,
        }
      }
      DatumKind::Integer(value) => {
        ExpressionKind::Constant(Literal::Integer(*value))
      }
      DatumKind::List(items) => ExpressionKind::List(self.arguments(items)?),
      DatumKind::Map(items) => {
        let mut keys = Vec::new();

        for item in items {
          if let DatumKind::Pair { key, label, .. } = &item.kind {
            let literal = Self::key(key);

            if keys.contains(&literal) {
              return Self::fail(CompileErrorKind::DuplicateKey, *label);
            }

            keys.push(literal);
          }
        }

        ExpressionKind::Map(
          items
            .iter()
            .map(|item| {
              if matches!(
                item.kind,
                DatumKind::Pair { .. } | DatumKind::Spread(_)
              ) {
                self
                  .entries(slice::from_ref(item), CoreForm::With)
                  .map(|mut entries| entries.pop().unwrap())
              } else {
                Self::fail(CompileErrorKind::MapEntry, item.span)
              }
            })
            .collect::<Result<Vec<(Option<Literal>, Expression)>>>()?,
        )
      }
      DatumKind::Nil => ExpressionKind::Constant(Literal::Nil),
      DatumKind::Pair { .. } => {
        return Self::fail(CompileErrorKind::Unexpected { text: ":" }, span);
      }
      DatumKind::Path { fields, object } => {
        let (object, fields) = self.path(object, fields, span)?;

        self.accesses(object, fields).kind
      }
      DatumKind::Prefixed { datum, prefix } => match prefix {
        Prefix::Quasiquote => self.quasiquote(datum)?,
        Prefix::Quote => ExpressionKind::Constant(self.quote(datum)?),
        Prefix::Splice | Prefix::Unquote => {
          return Self::fail(
            CompileErrorKind::Unexpected {
              text: prefix.text(),
            },
            span,
          );
        }
      },
      DatumKind::Spread(_) => {
        return Self::fail(CompileErrorKind::Unexpected { text: "&" }, span);
      }
      DatumKind::String(segments) => match segments.as_slice() {
        [] => ExpressionKind::Constant(Literal::String(String::new())),
        [Segment::Text(text)] => {
          ExpressionKind::Constant(Literal::String(text.clone()))
        }
        segments => ExpressionKind::Interpolate(
          segments
            .iter()
            .map(|segment| match segment {
              Segment::Hole(datum) => self.expression(datum),
              Segment::Text(text) => Expression {
                kind: ExpressionKind::Constant(Literal::String(text.clone())),
                span,
              },
            })
            .collect::<Vec<Expression>>(),
        ),
      },
      DatumKind::Symbol(name) => {
        self.occurrence(name, span, false);
        self.symbol(name, span)?
      }
    };

    Ok(kind)
  }

  fn expressions(&mut self, data: &[Datum]) -> Vec<Expression> {
    data.iter().map(|datum| self.expression(datum)).collect()
  }

  fn fail<T>(kind: CompileErrorKind, span: Span) -> Result<T> {
    Err(Self::error(kind, span))
  }

  fn flatten<'d>(&self, data: &'d [Datum]) -> Vec<&'d Datum> {
    data
      .iter()
      .flat_map(|datum| match self.core(datum) {
        Some((CoreForm::Begin, items)) if !items.is_empty() => {
          self.flatten(items)
        }
        _ => vec![datum],
      })
      .collect()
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

    self.scopes.push(variables);

    let pattern = self.pattern(name)?;

    let body = if bindings.is_empty() {
      self.body(body, span)?
    } else {
      Expression {
        kind: self.for_loop(bindings, body, span)?,
        span,
      }
    };

    self.scopes.pop();

    Ok(ExpressionKind::For {
      body: body.into(),
      list: list.into(),
      pattern,
    })
  }

  fn import(&mut self, items: &[Datum], span: Span) -> Result<Vec<Import>> {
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

    let mut name = path.rsplit('/').next().unwrap().to_string();

    let mut only = None;

    for option in options {
      match &option.kind {
        DatumKind::Pair {
          key: Key::Symbol(key),
          value: Some(value),
          ..
        } => match (key.as_str(), &value.kind) {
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
          Some(namespace) if namespace.exports.contains(name) => {
            Self::imported(&namespace.bindings[name])
          }
          Some(_) => {
            return Err(Self::error(
              CompileErrorKind::NotExported {
                module: path.clone(),
                name: name.clone(),
              },
              datum.span,
            ));
          }
          None => Binding::Global {
            assignable: false,
            index: self.environment.global(name),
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

  fn imported(binding: &Binding) -> Binding {
    match binding {
      Binding::Global { index, .. } => Binding::Global {
        assignable: false,
        index: *index,
      },
      binding => binding.clone(),
    }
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

  fn is_builtin(&self, name: &str) -> bool {
    !self.scopes.iter().any(|scope| scope.contains_key(name))
      && !self.namespace.bindings.contains_key(name)
      && self.environment.is_builtin(name)
  }

  fn is_capitalized(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_uppercase())
  }

  fn is_function(target: &Datum) -> bool {
    matches!(
      &target.kind,
      DatumKind::Form(items) if matches!(
        items.first(),
        Some(Datum { kind: DatumKind::Symbol(name), .. })
          if !Self::is_capitalized(name)
      )
    )
  }

  fn key(key: &Key) -> Literal {
    match key {
      Key::Integer(key) => Literal::Integer(*key),
      Key::String(key) | Key::Symbol(key) => Literal::String(key.clone()),
    }
  }

  fn label_value(
    &mut self,
    name: &str,
    label: Span,
    value: Option<&Datum>,
  ) -> Result<Expression> {
    if let Some(value) = value {
      Ok(self.expression(value))
    } else {
      self.occurrence(name, label, true);

      Ok(Expression {
        kind: self.symbol(name, label)?,
        span: label,
      })
    }
  }

  fn lambda(
    &mut self,
    name: &str,
    parameters: &[Datum],
    body: &[Datum],
    span: Span,
  ) -> Result<Lambda> {
    self.functions.push(Vec::new());

    let mut names = Names::new();

    for datum in parameters {
      match &datum.kind {
        DatumKind::Pair {
          key: Key::Symbol(name),
          label,
          ..
        } => names.push((name.clone(), *label)),
        _ => Self::names(datum, &mut names)?,
      }
    }

    let variables = self.create(names, false)?;

    self.scopes.push(variables);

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
          let default = value.as_deref().map(|value| self.expression(value));

          let variable = self.scopes.last().unwrap()[name].clone();

          if let Some(symbol) = variable.symbol.get() {
            self.index.symbols[symbol].kind = SymbolKind::Label;
          }

          labels.push(LabelParameter {
            default,
            name: self.environment.intern(name),
            variable,
          });
        }
        DatumKind::Spread(datum) if rest.is_none() && labels.is_empty() => {
          rest = Some(self.pattern(datum)?);
        }
        _ if rest.is_none() && labels.is_empty() => {
          positional.push(self.pattern(datum)?);
        }
        _ => {
          return Self::fail(CompileErrorKind::ParameterOrder, datum.span);
        }
      }
    }

    let body = self.body(body, span)?;

    self.scopes.pop();

    Ok(Lambda {
      body: body.into(),
      captures: self.functions.pop().unwrap(),
      labels,
      name: name.into(),
      names: Vec::new(),
      positional,
      rest,
    })
  }

  fn let_form(
    &mut self,
    bindings: &[Datum],
    body: &[Datum],
    span: Span,
  ) -> Result<ExpressionKind> {
    let depth = self.scopes.len();

    let bindings = bindings
      .chunks(2)
      .map(|binding| {
        let [name, value] = binding else {
          return Self::malformed(CoreForm::Let, binding[0].span);
        };

        let value = self.expression(value);

        let variables = self.variables(iter::once(name), false)?;

        self.scopes.push(variables);

        Ok((self.pattern(name)?, value))
      })
      .collect::<Result<Vec<(Pattern, Expression)>>>()?;

    let body = self.body(body, span)?;

    self.scopes.truncate(depth);

    Ok(ExpressionKind::Let {
      bindings,
      body: body.into(),
    })
  }

  fn local(&mut self, items: &[Datum], span: Span) -> Result<Expression> {
    let outer = mem::replace(&mut self.scope, span);

    let (target, value) = self.definition(items, span)?;

    self.scope = outer;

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

  fn lookup(&self, name: &str) -> Option<Reference> {
    if let Some(variable) =
      self.scopes.iter().rev().find_map(|scope| scope.get(name))
    {
      return Some(Reference::Variable(variable.clone()));
    }

    self
      .namespace
      .bindings
      .get(name)
      .cloned()
      .or_else(|| self.environment.resolve(name))
      .map(Reference::Binding)
  }

  fn malformed<T>(form: CoreForm, span: Span) -> Result<T> {
    Self::fail(
      CompileErrorKind::Malformed {
        usage: form.usage(),
      },
      span,
    )
  }

  fn member(&mut self, module: &str, name: &str, object: Span) {
    let start = object.end + 1;

    self.index.occurrences.push(Occurrence {
      referent: Referent::Member {
        module: module.into(),
        name: name.into(),
      },
      shorthand: false,
      span: Span::new(start, start + name.len()),
    });
  }

  fn named_let(
    &mut self,
    (name, name_span): (&str, Span),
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

    let variables = self.create(vec![(name.into(), name_span)], true)?;

    let variable = variables[name].clone();

    if let Some(symbol) = variable.symbol.get() {
      self.index.symbols[symbol].kind = SymbolKind::Function;
    }

    self.scopes.push(variables);

    let lambda = self.lambda(name, &parameters, body, span)?;

    self.scopes.pop();

    Ok(ExpressionKind::Loop(NamedLoop::new(
      arguments, lambda, variable,
    )))
  }

  fn names(datum: &Datum, names: &mut Names) -> Result {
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
          names.push((name.clone(), *label));
          Ok(())
        }
        _ => Ok(()),
      },
      DatumKind::Spread(datum) => Self::names(datum, names),
      DatumKind::Symbol(name) => {
        if name == "else" {
          return Self::fail(
            CompileErrorKind::Reserved { word: name.clone() },
            datum.span,
          );
        }

        if name != "_" && !Self::is_capitalized(name) {
          names.push((name.clone(), datum.span));
        }

        Ok(())
      }
      _ => Ok(()),
    }
  }

  pub(crate) fn new(
    environment: &'a mut E,
    namespace: Namespace,
    tolerant: bool,
  ) -> Self {
    Self {
      environment,
      errors: Vec::new(),
      failures: Vec::new(),
      functions: Vec::new(),
      globals: BTreeMap::new(),
      index: Index::default(),
      namespace,
      pending: BTreeSet::new(),
      scope: Span::default(),
      scopes: Vec::new(),
      tolerant,
    }
  }

  fn nil(span: Span) -> Expression {
    Expression {
      kind: ExpressionKind::Constant(Literal::Nil),
      span,
    }
  }

  fn occurrence(&mut self, name: &str, span: Span, shorthand: bool) {
    let referent = match self.lookup(name) {
      Some(Reference::Binding(_)) => match self.globals.get(name) {
        Some(symbol) => Referent::Symbol(*symbol),
        None => Referent::Builtin(name.into()),
      },
      Some(Reference::Variable(variable)) => match variable.symbol.get() {
        Some(symbol) => Referent::Symbol(symbol),
        None => return,
      },
      None => return,
    };

    let length = match referent {
      Referent::Symbol(symbol) => self.index.symbols[symbol].name.len(),
      _ => name.len(),
    };

    self.index.occurrences.push(Occurrence {
      referent,
      shorthand,
      span: Span::new(span.start, span.start + length),
    });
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
        self.occurrence(name, label, true);
        Ok(Pattern::Variable(self.scopes.last().unwrap()[name].clone()))
      }
      _ => unreachable!("only names can stand for their own values"),
    }
  }

  fn path<'d>(
    &mut self,
    object: &Datum,
    fields: &'d [String],
    span: Span,
  ) -> Result<(Expression, &'d [String])> {
    if let DatumKind::Symbol(name) = &object.kind
      && let Some(Reference::Binding(Binding::Module(module))) =
        self.lookup(name)
    {
      self.occurrence(name, object.span, false);

      self.member(&module, &fields[0], object.span);

      let binding = self.exported(&module, &fields[0], span)?;

      return Ok((
        Expression {
          kind: Self::binding(&fields[0], binding, span)?,
          span,
        },
        &fields[1..],
      ));
    }

    Ok((self.expression(object), fields))
  }

  fn path_name(datum: &Datum) -> String {
    match &datum.kind {
      DatumKind::Path { fields, object } => {
        format!("{}.{}", Self::path_name(object), fields.join("."))
      }
      DatumKind::Symbol(name) => name.clone(),
      _ => "(...)".into(),
    }
  }

  fn pattern(&mut self, datum: &Datum) -> Result<Pattern> {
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
                .map(|item| self.pattern(item))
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
      DatumKind::Symbol(name) if !Self::is_capitalized(name) => {
        self.occurrence(name, span, false);
        Pattern::Variable(self.scopes.last().unwrap()[name].clone())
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
          self.member(&module, &fields[0], object.span);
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
            return Self::fail(
              CompileErrorKind::Undefined { name: name.clone() },
              datum.span,
            );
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

  fn quasiquote(&mut self, datum: &Datum) -> Result<ExpressionKind> {
    match &datum.kind {
      DatumKind::Form(items) | DatumKind::List(items) => {
        Ok(ExpressionKind::List(
          items
            .iter()
            .map(|item| match &item.kind {
              DatumKind::Prefixed {
                datum,
                prefix: Prefix::Splice,
              } => Ok((Argument::Spread, self.expression(datum))),
              _ => Ok((
                Argument::Positional,
                Expression {
                  kind: self.quasiquote(item)?,
                  span: item.span,
                },
              )),
            })
            .collect::<Result<Vec<(Argument, Expression)>>>()?,
        ))
      }
      DatumKind::Prefixed {
        datum,
        prefix: Prefix::Unquote,
      } => Ok(self.expression(datum).kind),
      _ => Ok(ExpressionKind::Constant(self.quote(datum)?)),
    }
  }

  fn quote(&mut self, datum: &Datum) -> Result<Literal> {
    let mut symbol =
      |name: &str| Literal::Symbol(self.environment.intern(name));

    Ok(match &datum.kind {
      DatumKind::Accessor(name) => {
        Literal::List(vec![symbol("."), symbol(name)])
      }
      DatumKind::Arm { pattern, result } => Literal::List(vec![
        symbol("=>"),
        self.quote(pattern)?,
        self.quote(result)?,
      ]),
      DatumKind::Boolean(value) => Literal::Boolean(*value),
      DatumKind::Ellipsis => symbol("..."),
      DatumKind::Float(value) => Literal::Float(*value),
      DatumKind::Form(items) | DatumKind::List(items) => Literal::List(
        items
          .iter()
          .map(|item| self.quote(item))
          .collect::<Result<Vec<Literal>>>()?,
      ),
      DatumKind::Integer(value) => Literal::Integer(*value),
      DatumKind::Map(items) => Literal::Map(
        items
          .iter()
          .map(|item| match &item.kind {
            DatumKind::Pair {
              key,
              value: Some(value),
              ..
            } => Ok((Self::key(key), self.quote(value)?)),
            _ => Self::fail(CompileErrorKind::MapEntry, item.span),
          })
          .collect::<Result<Vec<(Literal, Literal)>>>()?,
      ),
      DatumKind::Nil => Literal::Nil,
      DatumKind::Pair { key, value, .. } => {
        let head = symbol(":");

        let key = match key {
          Key::Integer(key) => Literal::Integer(*key),
          Key::String(key) => Literal::String(key.clone()),
          Key::Symbol(key) => symbol(key),
        };

        let value = value
          .as_deref()
          .map(|value| self.quote(value))
          .transpose()?;

        Literal::List([head, key].into_iter().chain(value).collect())
      }
      DatumKind::Path { fields, object } => {
        let head = symbol(".");

        let fields = fields
          .iter()
          .map(|field| symbol(field))
          .collect::<Vec<Literal>>();

        let object = self.quote(object)?;

        Literal::List([head, object].into_iter().chain(fields).collect())
      }
      DatumKind::Prefixed { datum, prefix } => {
        let head = symbol(match prefix {
          Prefix::Quasiquote => "quasiquote",
          Prefix::Quote => "quote",
          Prefix::Splice => "unquote-splice",
          Prefix::Unquote => "unquote",
        });

        Literal::List(vec![head, self.quote(datum)?])
      }
      DatumKind::Spread(datum) => {
        Literal::List(vec![symbol("&"), self.quote(datum)?])
      }
      DatumKind::String(segments) => match segments.as_slice() {
        [] => Literal::String(String::new()),
        [Segment::Text(text)] => Literal::String(text.clone()),
        segments => {
          let head = symbol("interpolate");

          let segments = segments
            .iter()
            .map(|segment| match segment {
              Segment::Hole(datum) => self.quote(datum),
              Segment::Text(text) => Ok(Literal::String(text.clone())),
            })
            .collect::<Result<Vec<Literal>>>()?;

          Literal::List(iter::once(head).chain(segments).collect())
        }
      },
      DatumKind::Symbol(name) => symbol(name),
    })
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

  fn statement(&mut self, datum: &Datum) -> Result<Expression> {
    let span = datum.span;

    self.scope = span;

    let kind = match self.core(datum) {
      Some((CoreForm::Define, items)) => self.define(items, false, span)?,
      Some((CoreForm::DefineOnce, items)) => self.define(items, true, span)?,
      Some((CoreForm::Export, items)) => self.export(items)?,
      Some((CoreForm::Import, _)) => ExpressionKind::Constant(Literal::Nil),
      Some((CoreForm::Struct, items)) => {
        self.structure_definition(items, span)?
      }
      _ => return Ok(self.expression(datum)),
    };

    Ok(Expression { kind, span })
  }

  fn structure(
    &mut self,
    items: &[Datum],
    span: Span,
  ) -> Result<(String, Span, Structure)> {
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

    if !Self::is_capitalized(name) {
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
        } => (field, *label),
        DatumKind::Symbol(field) if positional == fields.len() => {
          positional += 1;
          (field, item.span)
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
        name: name.clone(),
        positional,
      },
    ))
  }

  fn structure_definition(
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

    let mut constructor = self.lambda(name, fields, &[], span)?;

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

    let predicate = format!("{name}?");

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
        name: predicate,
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

  fn symbol(&mut self, name: &str, span: Span) -> Result<ExpressionKind> {
    if matches!(name, "_" | "else") {
      return Self::fail(
        CompileErrorKind::Reserved { word: name.into() },
        span,
      );
    }

    match self.lookup(name) {
      Some(Reference::Binding(binding)) => {
        if self.functions.len() == 1
          && self.pending.contains(name)
          && matches!(binding, Binding::Global { .. })
        {
          return Self::fail(
            CompileErrorKind::UsedEarly { name: name.into() },
            span,
          );
        }

        Self::binding(name, binding, span)
      }
      Some(Reference::Variable(variable)) => {
        self.capture(&variable, span)?;

        Ok(ExpressionKind::Variable(variable))
      }
      None => Self::fail(
        match CoreForm::from_name(name) {
          Some(form) => CompileErrorKind::Malformed {
            usage: form.usage(),
          },
          None => CompileErrorKind::Undefined { name: name.into() },
        },
        span,
      ),
    }
  }

  fn symbol_global(
    &mut self,
    name: &str,
    span: Span,
    kind: SymbolKind,
    signature: Option<Span>,
  ) {
    self.globals.insert(name.into(), self.index.symbols.next());

    self.index.symbols.push(Symbol {
      definition: span,
      exported: false,
      kind,
      name: name.into(),
      scope: None,
      signature,
    });
  }

  fn target_names(target: &Datum) -> Result<Names> {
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
      && Self::is_capitalized(name)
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

  fn variables<'d>(
    &mut self,
    data: impl Iterator<Item = &'d Datum>,
    hoisted: bool,
  ) -> Result<BTreeMap<String, Rc<Variable>>> {
    let mut names = Names::new();

    for datum in data {
      Self::names(datum, &mut names)?;
    }

    self.create(names, hoisted)
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[derive(Default)]
  struct Foo {
    globals: usize,
    names: Table<NameId, String>,
    prototypes: usize,
    structures: Table<StructureId, Structure>,
  }

  impl Environment for Foo {
    type Error = ();

    fn add_structure(&mut self, structure: Structure) -> StructureId {
      self.structures.push(structure)
    }

    fn constant(&mut self, _literal: &Literal) -> ConstantId {
      ConstantId::new(0)
    }

    fn global(&mut self, _name: &str) -> GlobalId {
      self.globals += 1;
      GlobalId::new(self.globals - 1)
    }

    fn host(&mut self, name: &str) -> GlobalId {
      self.global(name)
    }

    fn import(&mut self, _module: &str) -> Result<Namespace, ()> {
      Err(())
    }

    fn intern(&mut self, name: &str) -> NameId {
      self
        .names
        .position(|n| n == name)
        .unwrap_or_else(|| self.names.push(name.into()))
    }

    fn is_builtin(&self, name: &str) -> bool {
      name == "+"
    }

    fn is_defined(&self, _global: GlobalId) -> bool {
      false
    }

    fn name(&self, name: NameId) -> &str {
      &self.names[name]
    }

    fn prototype(&mut self, _prototype: Prototype) -> PrototypeId {
      self.prototypes += 1;
      PrototypeId::new(self.prototypes - 1)
    }

    fn resolve(&self, name: &str) -> Option<Binding> {
      match name {
        "+" => Some(Binding::Global {
          assignable: false,
          index: GlobalId::new(0),
        }),
        "app" => Some(Binding::Host),
        _ => None,
      }
    }

    fn set_constructor(
      &mut self,
      _structure: StructureId,
      _prototype: PrototypeId,
    ) {
    }

    fn structure(&self, structure: StructureId) -> &Structure {
      &self.structures[structure]
    }
  }

  #[test]
  fn errors() {
    #[track_caller]
    fn case(source: &str, text: &str, message: &str) {
      let module = fy_syntax::parse("foo", source).unwrap();

      let script = Rc::new(Script {
        internal: false,
        name: "foo".into(),
        text: source.into(),
      });

      let Err(Failure::Compile(errors)) =
        compile(&script, &module, Namespace::default(), &mut Foo::default())
      else {
        panic!("{source} compiled");
      };

      assert_eq!(
        errors
          .iter()
          .map(|error| (error.span.text(source), error.kind.to_string()))
          .collect::<Vec<(&str, String)>>(),
        [(text, message.replace('~', "`"))]
      );
    }

    case("(+ x 1)", "x", "~x~ is not defined");
    case(
      "app",
      "app",
      "~app~ is lent by the host, import it with ~(import host/app)~",
    );
    case("(if 1 2)", "(if 1 2)", "expected ~(if test then else)~");
    case("if", "if", "expected ~(if test then else)~");
    case(
      "(cond 1 => 2)",
      "1 => 2",
      "expected ~(cond test => result ... else => result)~",
    );
    case(
      "(let (x) 1)",
      "x",
      "expected ~(let (name value ...) body ...)~",
    );
    case("(define x 1) (define x 2)", "x", "~x~ is already defined");
    case("(fn (x [x]) 1)", "x", "~x~ is already defined");
    case(
      "(define Foo 1)",
      "Foo",
      "only structs can have capitalized names",
    );
    case("(struct foo)", "foo", "struct names must be capitalized");
    case("(struct Foo a a)", "a", "~a~ is already defined");
    case(
      "(struct Foo Bar)",
      "Bar",
      "only structs can have capitalized names",
    );
    case("(struct Foo _)", "_", "~_~ can't be used as a name");
    case(
      "(struct Foo a) (fn ((Foo a b)) 1)",
      "(Foo a b)",
      "~Foo~ has 1 field, found 2",
    );
    case(
      "(struct Foo a) (fn ((Foo b: 1)) 1)",
      "b:",
      "~Foo~ has no field ~b~",
    );
    case(
      "(struct Foo a) (fn (Foo) 1)",
      "Foo",
      "match its fields with ~(Foo ...)~",
    );
    case(
      "(fn () (struct Foo))",
      "(struct Foo)",
      "~struct~ can only be used at the top of a file",
    );
    case(
      "(+ 1 (define x 1))",
      "(define x 1)",
      "~define~ can only be used at the top of a file or body",
    );
    case(
      "(macro (f) 1)",
      "(macro (f) 1)",
      "macros are not supported yet",
    );
    case(
      "(fn ([a & b c]) 1)",
      "& b",
      "~&~ must come last in a pattern",
    );
    case(
      "(fn ((or a b)) 1)",
      "(or a b)",
      "patterns inside ~or~ must bind the same names",
    );
    case("(fn (a: b) 1)", "b", "~b~ is not defined");
    case(
      "(fn (a: 1 b) 1)",
      "b",
      "parameters go in order: names, ~& rest~, then labels",
    );
    case("(fn (else) 1)", "else", "~else~ can't be used as a name");
    case("(set! + 1)", "+", "~+~ can't be assigned");
    case("{a: 1 a: 2}", "a:", "map has this key more than once");
    case("([1] 2)", "[1]", "lists and maps can't be called");
    case("()", "()", "~()~ has nothing to call");
    case("(export x)", "x", "~x~ is not defined");
    case(
      "(import foo bar)",
      "bar",
      "expected ~(import path/name as: name only: [name ...])~",
    );
  }

  #[test]
  fn index() {
    #[track_caller]
    fn case(source: &str, expected: &[(&str, SymbolKind, &[usize])]) {
      let module = fy_syntax::parse("foo", source).unwrap();

      let index = analyze(&module, &mut Foo::default()).index;

      assert_eq!(
        index
          .symbols
          .entries()
          .map(|(id, symbol)| {
            let spans = index
              .occurrences
              .iter()
              .filter(|occurrence| occurrence.referent == Referent::Symbol(id))
              .map(|occurrence| occurrence.span)
              .inspect(|span| assert_eq!(span.text(source), symbol.name))
              .map(|span| span.start)
              .collect::<Vec<usize>>();

            (symbol.name.as_str(), symbol.kind.clone(), spans)
          })
          .collect::<Vec<(&str, SymbolKind, Vec<usize>)>>(),
        expected
          .iter()
          .map(|(name, kind, spans)| (*name, kind.clone(), spans.to_vec()))
          .collect::<Vec<(&str, SymbolKind, Vec<usize>)>>(),
        "{source}"
      );
    }

    case(
      "(define (f x) (+ x bar)) (f 1)",
      &[
        ("f", SymbolKind::Function, &[26]),
        ("x", SymbolKind::Variable, &[11, 17]),
      ],
    );
    case(
      "(let (x 1) (let (x x) x))",
      &[
        ("x", SymbolKind::Variable, &[6, 19]),
        ("x", SymbolKind::Variable, &[17, 22]),
      ],
    );
    case(
      "(define [a] [1]) (set! a a)",
      &[("a", SymbolKind::Variable, &[9, 23, 25])],
    );
    case(
      "(struct Foo a) (Foo? Foo)",
      &[
        ("Foo", SymbolKind::Structure, &[16, 21]),
        ("a", SymbolKind::Field, &[12]),
      ],
    );
    case(
      "(import foo) foo.bar",
      &[("foo", SymbolKind::Module { path: "foo".into() }, &[13])],
    );
    case(
      "(fn (a b: 1) (a b:))",
      &[
        ("a", SymbolKind::Variable, &[5, 14]),
        ("b", SymbolKind::Label, &[16]),
      ],
    );
  }

  #[test]
  fn recovery() {
    let module = fy_syntax::parse("foo", "(fn (x) (+ a (if x)) x b)").unwrap();

    assert_eq!(
      analyze(&module, &mut Foo::default())
        .errors
        .into_iter()
        .map(|error| error.kind.to_string())
        .collect::<Vec<String>>(),
      [
        "`a` is not defined",
        "expected `(if test then else)`",
        "`b` is not defined",
      ]
    );
  }
}
