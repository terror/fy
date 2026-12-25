use super::*;

type Import = ((Name, Span), Binding, SymbolKind);

pub(crate) struct Analyzer<'a, E: Environment> {
  budget: usize,
  defined: BTreeSet<GlobalId>,
  definitions: Vec<Definition>,
  depth: usize,
  errors: Vec<CompileError>,
  expansion: Option<Rc<Expansion>>,
  failures: Vec<(Span, E::Error)>,
  pending: BTreeSet<Name>,
  resolver: Resolver<'a, E>,
  runaway: bool,
  scope: Span,
  tolerant: bool,
  transformers: Vec<Rc<Transformer>>,
}

impl<'a, E: Environment> Analyzer<'a, E> {
  const BUDGET: usize = 1 << 20;
  const MAX_DEPTH: usize = 256;
  const MAX_EXPANSIONS: usize = 128;

  fn access(&mut self, name: &str, object: Expression) -> ExpressionKind {
    ExpressionKind::Access {
      name: self.resolver.environment.intern(name),
      object: object.into(),
    }
  }

  fn accesses(
    &mut self,
    object: Expression,
    fields: &[String],
    path: Span,
  ) -> Expression {
    fields.iter().fold(object, |object, name| {
      let span = Self::field_span(object.span, name, path);

      Expression {
        kind: self.access(name, object),
        span,
      }
    })
  }

  fn alternative(&mut self, datum: &Datum) -> Result<Pattern> {
    let mut names = Names::new();

    pattern_names(datum, &mut names)?;

    let scope = self.resolver.scopes.last();

    for (name, _) in &names {
      scope[name].defined.set(false);
    }

    self.pattern(datum)
  }

  pub(crate) fn analyze(
    mut self,
    module: &Module,
    locals: &[String],
  ) -> (Lambda, Analysis<E::Error>) {
    self.resolver.functions.push(Vec::new());

    let positional = self.locals(locals);

    let mut level = Level::Top(BTreeSet::new());

    let statements = self.unfold(
      Self::statements(module.data.iter().map(Cow::Borrowed).collect(), None),
      &mut level,
      &mut BTreeSet::new(),
    );

    let mut statements = if self.tolerant || self.failures.is_empty() {
      statements
    } else {
      Vec::new()
    };

    if let Level::Top(mut declared) = level {
      statements.retain(|Statement { datum, expansion }| {
        let result = self.expanding(expansion.clone(), |this| {
          this.declare(datum, &mut declared)
        });

        let Err(error) = result else {
          return true;
        };

        self.report(error);

        !matches!(self.resolver.core(datum), Some((CoreForm::Struct, _)))
      });
    }

    let mut expressions = Vec::new();

    for Statement { datum, expansion } in &statements {
      self.transformers.clear();

      let result = self.expanding(expansion.clone(), |this| {
        this.isolate(datum.span, |this| this.statement(datum))
      });

      match result {
        Ok(expression) => {
          self.record(datum, &expression);
          expressions.push(expression);
        }
        Err(error) => self.report(error),
      }
    }

    self.finish(expressions, positional)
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

        let object = self.accesses(object, fields, target.span);

        Ok(ExpressionKind::AssignField {
          name: self.resolver.environment.intern(name),
          object: object.into(),
          value: value.into(),
        })
      }
      DatumKind::Symbol(name) => {
        self.resolver.occurrence(name, target.span, false);
        match self.resolver.lookup(name) {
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
            self.resolver.capture(&variable, target.span)?;

            variable.assigned.set(true);

            Ok(ExpressionKind::Assign {
              value: value.into(),
              variable,
            })
          }
          None => Self::fail(self.resolver.undefined(name), target.span),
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
      Binding::Macro(_) => {
        Self::fail(CompileErrorKind::MacroValue { name: name.into() }, span)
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
    let statements = self.unfold(
      Self::statements(
        data.iter().map(Cow::Borrowed).collect(),
        self.expansion.as_ref(),
      ),
      &mut Level::Body,
      &mut BTreeSet::new(),
    );

    let names = self.body_names(&statements)?;

    let variables = self.resolver.create(names, true, self.scope)?;

    for Statement { datum, .. } in &statements {
      if let Some((CoreForm::Define, [target, ..])) = self.resolver.core(datum)
        && let DatumKind::Form(items) = &target.kind
        && is_function(target)
        && let DatumKind::Symbol(name) = &items[0].kind
        && let Some(symbol) = variables[name].symbol.get()
      {
        let symbol = &mut self.resolver.index.symbols[symbol];
        symbol.kind = SymbolKind::Function;
        symbol.signature = Some(target.span);
      }
    }

    let mut expressions = self.scoped(variables.clone(), |this| {
      statements
        .iter()
        .map(|Statement { datum, expansion }| {
          this.expanding(expansion.clone(), |this| {
            match this.resolver.core(datum) {
              Some((CoreForm::Define, items)) => this.local(items, datum.span),
              _ => Ok(this.expression(datum)),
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
      self.expanding(expansion.clone(), |this| {
        match this.resolver.core(datum) {
          Some((CoreForm::Define, [target, ..])) => {
            names.extend(target_names(target)?);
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

    Ok(names)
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

  fn call(&mut self, items: &[Datum]) -> Result<ExpressionKind> {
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

  fn claim(declared: &mut BTreeSet<Name>, name: &Name, span: Span) -> Result {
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

  fn cond(&mut self, items: &[Datum], span: Span) -> Result<ExpressionKind> {
    let Some((last, arms)) = items.split_last() else {
      return Self::malformed(CoreForm::Cond, span);
    };

    let otherwise = match &last.kind {
      DatumKind::Arm { pattern, result } if pattern.is_keyword("else") => {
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
      CoreForm::If => self.if_form(items, span),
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
      CoreForm::Match => self.match_form(items, span),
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
      CoreForm::Thread => self.thread(items, span),
      CoreForm::Try => self.try_form(items, span),
      CoreForm::Unless => {
        let (test, body) = self.tested(form, items, span)?;

        Ok(ExpressionKind::If {
          otherwise: body.into(),
          test: test.into(),
          then: Self::nil(span).into(),
        })
      }
      CoreForm::Update => self.update(items, span),
      CoreForm::When => {
        let (test, body) = self.tested(form, items, span)?;

        Ok(ExpressionKind::If {
          otherwise: Self::nil(span).into(),
          test: test.into(),
          then: body.into(),
        })
      }
      CoreForm::While => {
        let (test, body) = self.tested(form, items, span)?;

        Ok(ExpressionKind::While {
          body: body.into(),
          test: test.into(),
        })
      }
      CoreForm::With => self.with_form(items, span),
    }
  }

  fn declare(
    &mut self,
    datum: &Datum,
    declared: &mut BTreeSet<Name>,
  ) -> Result {
    let Some((form, items)) = self.resolver.core(datum) else {
      return Ok(());
    };

    let names = match (form, items) {
      (CoreForm::Define | CoreForm::DefineOnce, [target, ..]) => {
        target_names(target)?
      }
      (CoreForm::Struct, items) => {
        vec![self.declare_structure(items, datum.span, declared)?]
      }
      _ => return Ok(()),
    };

    let signature = items
      .first()
      .filter(|target| is_function(target))
      .map(|target| target.span);

    for (name, span) in names {
      Self::claim(declared, &name, span)?;

      if form != CoreForm::Struct {
        self.resolver.symbol_global(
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

      let index = match self.resolver.namespace.bindings.get(&name) {
        Some(Binding::Global {
          assignable: true,
          index,
        }) => *index,
        _ => self.resolver.environment.global(&name.text),
      };

      if !self.resolver.environment.is_defined(index) {
        self.pending.insert(name.clone());
      }

      self.resolver.namespace.bindings.insert(
        name,
        Binding::Global {
          assignable: true,
          index,
        },
      );
    }

    Ok(())
  }

  fn declare_structure(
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

  fn define(
    &mut self,
    items: &[Datum],
    once: bool,
    span: Span,
  ) -> Result<ExpressionKind> {
    let (target, value) = self.definition(items, span)?;

    let names = target_names(target)?;

    let globals = names
      .iter()
      .map(
        |(name, _)| match self.resolver.namespace.bindings.get(name)? {
          Binding::Global { index, .. } => Some(*index),
          Binding::Host
          | Binding::Macro(_)
          | Binding::Module(_)
          | Binding::Structure(_) => None,
        },
      )
      .collect::<Option<Vec<GlobalId>>>();

    let Some(globals) = globals else {
      return Ok(ExpressionKind::Constant(Literal::Nil));
    };

    self.defined.extend(&globals);

    for (name, _) in &names {
      self.pending.remove(name);
    }

    if matches!(target.kind, DatumKind::Symbol(_)) || is_function(target) {
      return Ok(ExpressionKind::Define {
        index: globals[0],
        once,
        value: value.into(),
      });
    }

    if once {
      return Self::malformed(CoreForm::DefineOnce, span);
    }

    let symbols = self.resolver.index.symbols.next();

    let variables = self.resolver.create(names.clone(), false, self.scope)?;

    self.resolver.index.symbols.truncate(symbols);

    for (name, variable) in &variables {
      variable
        .symbol
        .set(self.resolver.globals.get(name).copied());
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

  fn definition<'d>(
    &mut self,
    items: &'d [Datum],
    span: Span,
  ) -> Result<(&'d Datum, Expression)> {
    let Some((target, rest)) = items.split_first() else {
      return Self::malformed(CoreForm::Define, span);
    };

    if let DatumKind::Form(head) = &target.kind
      && is_function(target)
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

  fn distinct_keys(data: &[Datum]) -> Result {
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

  fn entries(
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

  fn error(kind: CompileErrorKind, span: Span) -> CompileError {
    CompileError::new(kind, span)
  }

  fn expand(
    &mut self,
    datum: &Datum,
  ) -> Result<Option<(Rc<Expansion>, Datum)>> {
    let DatumKind::Form(items) = &datum.kind else {
      return Ok(None);
    };

    let Some((head, items)) = items.split_first() else {
      return Ok(None);
    };

    let Some(transformer) = self.transformer(head) else {
      return Ok(None);
    };

    self.transformers.push(transformer.clone());

    let span = datum.span;

    self.runaway = self.expansion.as_ref().is_some_and(|expansion| {
      self.runaway || expansion.depth >= Self::MAX_EXPANSIONS
    });

    if self.runaway {
      return Self::fail(CompileErrorKind::MacroDepth, span);
    }

    let Some((rule, fragments)) = transformer
      .rules
      .iter()
      .find_map(|rule| Some((rule, rule.matches(items)?)))
    else {
      return Self::fail(
        CompileErrorKind::MacroArguments {
          usage: transformer
            .rules
            .iter()
            .map(|rule| format!("`{}`", rule.usage(&transformer.name)))
            .collect::<Vec<String>>()
            .join(" or "),
        },
        span,
      );
    };

    let mark = self.resolver.environment.mark(&transformer.origin);

    let mut data = Expander {
      budget: &mut self.budget,
      mark,
      span,
    }
    .expand(&rule.template, &fragments)?;

    let expanded = if data.len() == 1 {
      data.pop().unwrap()
    } else {
      let mark = self.resolver.environment.mark(&Origin::Prelude);

      let begin = Datum {
        kind: DatumKind::Symbol(Name::from(CoreForm::Begin.name()).mark(mark)),
        span,
      };

      Datum {
        kind: DatumKind::Form(iter::once(begin).chain(data).collect()),
        span,
      }
    };

    if expanded.measure().depth > Self::MAX_DEPTH {
      return Self::fail(CompileErrorKind::MacroDepth, span);
    }

    Ok(Some((
      Expansion::new(&transformer.name, self.expansion.clone()),
      expanded,
    )))
  }

  fn expanding<T>(
    &mut self,
    expansion: Option<Rc<Expansion>>,
    f: impl FnOnce(&mut Self) -> Result<T>,
  ) -> Result<T> {
    let outer = mem::replace(&mut self.expansion, expansion);

    let result = f(self).map_err(|error| self.locate(error));

    self.expansion = outer;

    result
  }

  fn export(&mut self, items: &[Datum]) -> Result<ExpressionKind> {
    for datum in items {
      let DatumKind::Symbol(name) = &datum.kind else {
        return Self::malformed(CoreForm::Export, datum.span);
      };

      let Some(binding) = self.resolver.namespace.bindings.get(name) else {
        return Self::fail(self.resolver.undefined(name), datum.span);
      };

      let predicate = matches!(binding, Binding::Structure(_))
        .then(|| name.append("?"))
        .filter(|name| self.resolver.namespace.bindings.contains_key(name));

      self.resolver.occurrence(name, datum.span, false);

      self.resolver.namespace.exports.insert(name.clone());
      self.resolver.namespace.exports.extend(predicate);
    }

    Ok(ExpressionKind::Constant(Literal::Nil))
  }

  fn exported(
    &mut self,
    module: &str,
    name: &str,
    span: Span,
  ) -> Result<Binding> {
    let namespace =
      self.resolver.environment.import(module).unwrap_or_default();

    if namespace.exports.contains(&name.into()) {
      Ok(Self::imported(&namespace.bindings[&name.into()]))
    } else {
      Self::fail(Self::not_exported(module, name, &namespace), span)
    }
  }

  fn expression(&mut self, datum: &Datum) -> Expression {
    self.depth += 1;

    let kind = self
      .isolate(datum.span, |this| {
        if this.depth > Self::MAX_DEPTH {
          return Self::fail(CompileErrorKind::Nested, datum.span);
        }

        this.expression_kind(datum)
      })
      .unwrap_or_else(|error| {
        self.report(error);
        ExpressionKind::Constant(Literal::Nil)
      });

    self.depth -= 1;

    Expression {
      kind,
      span: datum.span,
    }
  }

  fn expression_kind(&mut self, datum: &Datum) -> Result<ExpressionKind> {
    let span = datum.span;

    let kind = match &datum.kind {
      DatumKind::Accessor(name) => ExpressionKind::Constant(Literal::Accessor(
        self.resolver.environment.intern(name),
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

        if let Some((form, items)) = self.resolver.core(datum) {
          self.core_form(form, items, span)?
        } else if let Some((expansion, datum)) = self.expand(datum)? {
          self.expanding(Some(expansion), |this| {
            Ok(this.expression(&datum).kind)
          })?
        } else {
          self.call(items)?
        }
      }
      DatumKind::Integer(value) => {
        ExpressionKind::Constant(Literal::Integer(*value))
      }
      DatumKind::List(items) => ExpressionKind::List(self.arguments(items)?),
      DatumKind::Map(items) => {
        ExpressionKind::Map(self.entries(items, CompileErrorKind::MapEntry)?)
      }
      DatumKind::Nil => ExpressionKind::Constant(Literal::Nil),
      DatumKind::Pair { .. } => {
        return Self::fail(CompileErrorKind::Unexpected { text: ":" }, span);
      }
      DatumKind::Path { fields, object } => {
        let (object, fields) = self.path(object, fields, span)?;

        self.accesses(object, fields, span).kind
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
        self.resolver.occurrence(name, span, false);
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

  fn field_span(object: Span, name: &str, path: Span) -> Span {
    let end = object.end + 1 + name.len();

    if object.start == path.start && end <= path.end {
      Span::new(object.start, end)
    } else {
      path
    }
  }

  fn finish(
    mut self,
    expressions: Vec<Expression>,
    positional: Vec<Pattern>,
  ) -> (Lambda, Analysis<E::Error>) {
    self
      .errors
      .sort_by_key(|error| (error.span.start, error.span.end));

    self.errors.dedup();

    self
      .resolver
      .index
      .occurrences
      .sort_by_key(|occurrence| (occurrence.span.start, occurrence.span.end));

    self.resolver.index.occurrences.dedup();

    for name in &self.resolver.namespace.exports {
      if let Some(symbol) = self.resolver.globals.get(name) {
        self.resolver.index.symbols[*symbol].exported = true;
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
        positional,
        rest: None,
      },
      Analysis {
        defined: self.defined,
        definitions: self.definitions,
        errors: self.errors,
        failures: self.failures,
        index: self.resolver.index,
        namespace: self.resolver.namespace,
      },
    )
  }

  fn flatten<'d>(
    &self,
    statements: Vec<Statement<'d>>,
    defined: &mut BTreeSet<Name>,
  ) -> Vec<Statement<'d>> {
    for Statement { datum, .. } in &statements {
      let names = match self.resolver.core(datum) {
        Some((CoreForm::Define | CoreForm::DefineOnce, [target, ..])) => {
          target_names(target).unwrap_or_default()
        }
        _ => Names::new(),
      };

      defined.extend(names.into_iter().map(|(name, _)| name));
    }

    statements
      .into_iter()
      .flat_map(|statement| {
        if Self::is_shadowed(&statement.datum, defined)
          || !matches!(
            self.resolver.core(&statement.datum),
            Some((CoreForm::Begin, items)) if !items.is_empty()
          )
        {
          return vec![statement];
        }

        let Statement { datum, expansion } = statement;

        let items = match datum {
          Cow::Borrowed(Datum {
            kind: DatumKind::Form(items),
            ..
          }) => items[1..].iter().map(Cow::Borrowed).collect(),
          Cow::Owned(Datum {
            kind: DatumKind::Form(items),
            ..
          }) => items.into_iter().skip(1).map(Cow::Owned).collect(),
          _ => unreachable!("core forms are forms"),
        };

        self.flatten(Self::statements(items, expansion.as_ref()), defined)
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

  fn if_form(&mut self, items: &[Datum], span: Span) -> Result<ExpressionKind> {
    let [test, then, otherwise] = items else {
      return Self::malformed(CoreForm::If, span);
    };

    Ok(ExpressionKind::If {
      test: self.expression(test).into(),
      then: self.expression(then).into(),
      otherwise: self.expression(otherwise).into(),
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
        index: self.resolver.environment.host(host),
      };

      return Ok(vec![((name, *path_span), binding, SymbolKind::Variable)]);
    }

    let namespace = match self.resolver.environment.import(path) {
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

    self.imported_names(path, only, namespace.as_ref())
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

  fn imported_names(
    &mut self,
    path: &str,
    names: &[Datum],
    namespace: Option<&Namespace>,
  ) -> Result<Vec<Import>> {
    names
      .iter()
      .map(|datum| {
        let DatumKind::Symbol(name) = &datum.kind else {
          return Self::malformed(CoreForm::Import, datum.span);
        };

        let binding = match namespace {
          Some(namespace)
            if namespace.exports.contains(&name.text.as_str().into()) =>
          {
            Self::imported(&namespace.bindings[&name.text.as_str().into()])
          }
          Some(namespace) => {
            return Self::fail(
              Self::not_exported(path, &name.text, namespace),
              datum.span,
            );
          }
          None => Binding::Global {
            assignable: false,
            index: self.resolver.environment.global(&name.text),
          },
        };

        Ok((
          (name.clone(), datum.span),
          binding,
          SymbolKind::Imported {
            module: path.into(),
          },
        ))
      })
      .collect()
  }

  fn instance_pattern(
    &mut self,
    index: StructureId,
    items: &[Datum],
    span: Span,
  ) -> Result<Pattern> {
    let structure = self.resolver.environment.structure(index).clone();

    let mut fields = Vec::new();

    let mut positional = 0;

    for item in items {
      if let DatumKind::Pair { key, label, value } = &item.kind {
        let Key::Symbol(name) = key else {
          return Self::fail(CompileErrorKind::Pattern, item.span);
        };

        let field = self.resolver.environment.intern(&name.text);

        let Some(field) =
          structure.fields.position(|candidate| *candidate == field)
        else {
          return Self::fail(
            CompileErrorKind::UndefinedField {
              field: name.to_string(),
              name: structure.name,
              suggestion: Suggestion::closest(
                &name.text,
                structure
                  .fields
                  .iter()
                  .map(|field| self.resolver.environment.name(*field).into()),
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

  fn is_shadowed(datum: &Datum, defined: &BTreeSet<Name>) -> bool {
    matches!(
      &datum.kind,
      DatumKind::Form(items) if matches!(
        items.first(),
        Some(Datum { kind: DatumKind::Symbol(name), .. })
          if defined.contains(name)
      )
    )
  }

  fn isolate<T>(
    &mut self,
    scope: Span,
    f: impl FnOnce(&mut Self) -> Result<T>,
  ) -> Result<T> {
    let functions = self.resolver.functions.len();

    let scopes = self.resolver.scopes.len();

    let outer = mem::replace(&mut self.scope, scope);

    let result = grow(|| f(self));

    self.resolver.functions.truncate(functions);
    self.resolver.scopes.truncate(scopes);
    self.scope = outer;

    result
  }

  fn key(key: &Key) -> Literal {
    match key {
      Key::Integer(key) => Literal::Integer(*key),
      Key::String(key) => Literal::String(key.clone()),
      Key::Symbol(key) => Literal::String(key.text.clone()),
    }
  }

  fn label_value(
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

  fn lambda(
    &mut self,
    name: &str,
    parameters: &[Datum],
    body: &[Datum],
    span: Span,
  ) -> Result<Lambda> {
    self.isolate(self.scope, |this| {
      this.resolver.functions.push(Vec::new());

      let mut names = Names::new();

      for datum in parameters {
        match &datum.kind {
          DatumKind::Pair {
            key: Key::Symbol(name),
            label,
            ..
          } => names.push((name.clone(), *label)),
          _ => pattern_names(datum, &mut names)?,
        }
      }

      let variables = this.resolver.create(names, false, this.scope)?;

      this.resolver.scopes.push(variables);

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

            let variable = this.resolver.scopes.last()[name].clone();

            variable.defined.set(true);

            if let Some(symbol) = variable.symbol.get() {
              this.resolver.index.symbols[symbol].kind = SymbolKind::Label;
            }

            labels.push(LabelParameter {
              default,
              name: this.resolver.environment.intern(&name.text),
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
        captures: this.resolver.functions.pop().unwrap(),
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

          this.resolver.scopes.push(variables);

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

  fn list(items: Vec<(Argument, Expression)>) -> ExpressionKind {
    let constant = items.iter().all(|(argument, expression)| {
      *argument == Argument::Positional
        && matches!(expression.kind, ExpressionKind::Constant(_))
    });

    if !constant {
      return ExpressionKind::List(items);
    }

    ExpressionKind::Constant(Literal::List(
      items
        .into_iter()
        .filter_map(|(_, expression)| match expression.kind {
          ExpressionKind::Constant(literal) => Some(literal),
          _ => None,
        })
        .collect(),
    ))
  }

  fn local(&mut self, items: &[Datum], span: Span) -> Result<Expression> {
    let (target, value) =
      self.isolate(span, |this| this.definition(items, span))?;

    let pattern = if is_function(target) {
      self.variable_pattern(&target_names(target)?[0].0)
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

  fn locals(&mut self, names: &[String]) -> Vec<Pattern> {
    let function = self.resolver.functions.len() - 1;

    let variables = names
      .iter()
      .map(|name| {
        let variable = Variable::new(
          self.resolver.environment.intern(name),
          function,
          false,
        );

        variable.defined.set(true);

        (Name::from(name.as_str()), variable)
      })
      .collect::<Vec<(Name, Rc<Variable>)>>();

    let patterns = variables
      .iter()
      .map(|(_, variable)| Pattern::Variable(variable.clone()))
      .collect();

    self.resolver.scopes.push(variables.into_iter().collect());

    patterns
  }

  fn locate(&self, error: CompileError) -> CompileError {
    if error.expansion.is_none() {
      CompileError {
        expansion: self.expansion.clone(),
        ..error
      }
    } else {
      error
    }
  }

  fn macro_definition(
    &mut self,
    items: &[Datum],
    span: Span,
  ) -> Result<(Name, Span, Transformer)> {
    let Some((target, templates)) = items.split_first() else {
      return Self::malformed(CoreForm::Macro, span);
    };

    if templates.is_empty() {
      return Self::malformed(CoreForm::Macro, span);
    }

    let (name, name_span, rules) = match &target.kind {
      DatumKind::Form(items) => {
        let Some((
          Datum {
            kind: DatumKind::Symbol(name),
            span,
          },
          pattern,
        )) = items.split_first()
        else {
          return Self::malformed(CoreForm::Macro, target.span);
        };

        (name, *span, vec![Rule::new(pattern, templates)?])
      }
      DatumKind::Symbol(name) => {
        let rules = templates
          .iter()
          .map(|datum| {
            if let DatumKind::Arm { pattern, result } = &datum.kind
              && let DatumKind::Form(items) = &pattern.kind
              && let Some((head, pattern)) = items.split_first()
              && matches!(&head.kind, DatumKind::Symbol(other) if other == name)
            {
              Rule::new(pattern, slice::from_ref(result))
            } else {
              Self::malformed(CoreForm::Macro, datum.span)
            }
          })
          .collect::<Result<Vec<Rule>>>()?;

        (name, target.span, rules)
      }
      _ => return Self::malformed(CoreForm::Macro, target.span),
    };

    if is_capitalized(&name.text) {
      return Self::fail(CompileErrorKind::Capitalized, name_span);
    }

    if matches!(name.text.as_str(), "_" | "else") {
      return Self::fail(
        CompileErrorKind::Reserved {
          word: name.to_string(),
        },
        name_span,
      );
    }

    Ok((
      name.clone(),
      name_span,
      Transformer {
        name: name.to_string(),
        origin: self.resolver.origin.clone(),
        rules,
      },
    ))
  }

  fn malformed<T>(form: CoreForm, span: Span) -> Result<T> {
    Self::fail(
      CompileErrorKind::Malformed {
        usage: form.usage(),
      },
      span,
    )
  }

  fn map(entries: Vec<(Literal, Expression)>) -> ExpressionKind {
    let constant = entries
      .iter()
      .all(|(_, value)| matches!(value.kind, ExpressionKind::Constant(_)));

    if !constant {
      return ExpressionKind::Map(
        entries
          .into_iter()
          .map(|(key, value)| (Some(key), value))
          .collect(),
      );
    }

    ExpressionKind::Constant(Literal::Map(
      entries
        .into_iter()
        .filter_map(|(key, value)| match value.kind {
          ExpressionKind::Constant(literal) => Some((key, literal)),
          _ => None,
        })
        .collect(),
    ))
  }

  fn match_form(
    &mut self,
    items: &[Datum],
    span: Span,
  ) -> Result<ExpressionKind> {
    let Some((value, arms)) = items.split_first() else {
      return Self::malformed(CoreForm::Match, span);
    };

    Ok(ExpressionKind::Match {
      value: self.expression(value).into(),
      arms: self.arms(arms, CoreForm::Match, span)?,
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

    let variables = self.resolver.create(
      vec![(name.clone(), name_span)],
      true,
      self.scope,
    )?;

    let variable = variables[name].clone();

    if let Some(symbol) = variable.symbol.get() {
      self.resolver.index.symbols[symbol].kind = SymbolKind::Function;
    }

    let lambda = self.scoped(variables, |this| {
      this.lambda(&name.text, &parameters, body, span)
    })?;

    Ok(ExpressionKind::Loop(NamedLoop::new(
      arguments, lambda, variable,
    )))
  }

  pub(crate) fn new(
    environment: &'a mut E,
    namespace: Namespace,
    origin: Origin,
    tolerant: bool,
  ) -> Self {
    Self {
      budget: Self::BUDGET,
      defined: BTreeSet::new(),
      definitions: Vec::new(),
      depth: 0,
      errors: Vec::new(),
      expansion: None,
      failures: Vec::new(),
      pending: BTreeSet::new(),
      resolver: Resolver::new(environment, namespace, origin),
      runaway: false,
      scope: Span::default(),
      tolerant,
      transformers: Vec::new(),
    }
  }

  fn nil(span: Span) -> Expression {
    Expression {
      kind: ExpressionKind::Constant(Literal::Nil),
      span,
    }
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

  fn pair_pattern(
    &mut self,
    key: &Key,
    label: Span,
    value: Option<&Datum>,
  ) -> Result<Pattern> {
    match (key, value) {
      (_, Some(value)) => self.pattern(value),
      (Key::Symbol(name), None) => {
        self.resolver.occurrence(name, label, true);

        Ok(self.variable_pattern(name))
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
        self.resolver.lookup(name)
    {
      self.resolver.occurrence(name, object.span, false);

      self.resolver.member(&module, &fields[0], object, span);

      let binding = self.exported(&module, &fields[0], span)?;

      let member = Self::field_span(object.span, &fields[0], span);

      return Ok((
        Expression {
          kind: Self::binding(&fields[0], binding, span)?,
          span: member,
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
      DatumKind::Symbol(name) => name.to_string(),
      _ => "(...)".into(),
    }
  }

  fn pattern(&mut self, datum: &Datum) -> Result<Pattern> {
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

        if head.is_keyword("or") && !items.is_empty() {
          Pattern::Or(
            items
              .iter()
              .map(|item| self.alternative(item))
              .collect::<Result<Vec<Pattern>>>()?,
          )
        } else if head.is_keyword("when") {
          let [pattern, test] = items else {
            return Self::fail(CompileErrorKind::Pattern, span);
          };

          Pattern::Guard {
            pattern: self.pattern(pattern)?.into(),
            test: self.expression(test).into(),
          }
        } else {
          let structure = self.pattern_structure(head)?;

          self.instance_pattern(structure, items, span)?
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
      DatumKind::Symbol(_) if datum.is_keyword("_") => Pattern::Any,
      DatumKind::Symbol(name) if !is_capitalized(&name.text) => {
        self.resolver.occurrence(name, span, false);
        self.variable_pattern(name)
      }
      DatumKind::Path { .. } | DatumKind::Symbol(_) => {
        let index = self.pattern_structure(datum)?;

        let structure = self.resolver.environment.structure(index);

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
              self.resolver.lookup(name) =>
        {
          self.resolver.occurrence(name, object.span, false);
          self
            .resolver
            .member(&module, &fields[0], object, datum.span);
          self.exported(&module, &fields[0], datum.span)?
        }
        _ => return Self::fail(CompileErrorKind::Pattern, datum.span),
      },
      DatumKind::Symbol(name) => {
        self.resolver.occurrence(name, datum.span, false);
        match self.resolver.lookup(name) {
          Some(Reference::Binding(binding)) => binding,
          Some(Reference::Variable(_)) => {
            return Self::fail(CompileErrorKind::Pattern, datum.span);
          }
          None => {
            return Self::fail(self.resolver.undefined(name), datum.span);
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

  fn prepare(
    &mut self,
    datum: &Datum,
    declared: &mut BTreeSet<Name>,
  ) -> Result {
    match self.resolver.core(datum) {
      Some((CoreForm::Import, items)) => {
        for ((name, span), binding, kind) in self.import(items, datum.span)? {
          match Self::claim(declared, &name, span) {
            Ok(()) => {
              self.resolver.symbol_global(&name, span, kind, None);
              self.resolver.namespace.bindings.insert(name, binding);
            }
            Err(error) => self.report(error),
          }
        }
      }
      Some((CoreForm::Macro, items)) => {
        let (name, span, transformer) =
          self.macro_definition(items, datum.span)?;

        Self::claim(declared, &name, span)?;

        let signature = Some(items[0].span);

        self
          .resolver
          .symbol_global(&name, span, SymbolKind::Macro, signature);

        self
          .resolver
          .namespace
          .bindings
          .insert(name, Binding::Macro(transformer.into()));
      }
      _ => {}
    }

    Ok(())
  }

  fn quasiquote(&mut self, datum: &Datum) -> Result<ExpressionKind> {
    Ok(self.quoted(datum, Some(0))?.kind)
  }

  fn quote(&mut self, datum: &Datum) -> Result<Literal> {
    match self.quoted(datum, None)?.kind {
      ExpressionKind::Constant(literal) => Ok(literal),
      kind => unreachable!("{kind:?} is not a constant"),
    }
  }

  fn quoted(
    &mut self,
    datum: &Datum,
    level: Option<usize>,
  ) -> Result<Expression> {
    Ok(Expression {
      kind: grow(|| self.quoted_kind(datum, level))?,
      span: datum.span,
    })
  }

  fn quoted_entry(
    &mut self,
    datum: &Datum,
    level: Option<usize>,
  ) -> Result<(Literal, Expression)> {
    match &datum.kind {
      DatumKind::Pair {
        key,
        value: Some(value),
        ..
      } => Ok((Self::key(key), self.quoted(value, level)?)),
      _ => Self::fail(CompileErrorKind::MapEntry, datum.span),
    }
  }

  fn quoted_item(
    &mut self,
    datum: &Datum,
    level: Option<usize>,
  ) -> Result<(Argument, Expression)> {
    match &datum.kind {
      DatumKind::Prefixed {
        datum,
        prefix: Prefix::Splice,
      } if level == Some(0) => Ok((Argument::Spread, self.expression(datum))),
      _ => Ok((Argument::Positional, self.quoted(datum, level)?)),
    }
  }

  fn quoted_kind(
    &mut self,
    datum: &Datum,
    level: Option<usize>,
  ) -> Result<ExpressionKind> {
    let span = datum.span;

    let constant = ExpressionKind::Constant;

    Ok(match &datum.kind {
      DatumKind::Accessor(name) => {
        let name = self.quoted_symbol(name, span);
        self.tagged(".", span, vec![name])
      }
      DatumKind::Arm { pattern, result } => {
        let items =
          vec![self.quoted(pattern, level)?, self.quoted(result, level)?];

        self.tagged("=>", span, items)
      }
      DatumKind::Boolean(value) => constant(Literal::Boolean(*value)),
      DatumKind::Ellipsis => self.quoted_symbol("...", span).kind,
      DatumKind::Float(value) => constant(Literal::Float(*value)),
      DatumKind::Form(items) | DatumKind::List(items) => Self::list(
        items
          .iter()
          .map(|item| self.quoted_item(item, level))
          .collect::<Result<Vec<(Argument, Expression)>>>()?,
      ),
      DatumKind::Integer(value) => constant(Literal::Integer(*value)),
      DatumKind::Map(items) => {
        Self::distinct_keys(items)?;

        Self::map(
          items
            .iter()
            .map(|item| self.quoted_entry(item, level))
            .collect::<Result<Vec<(Literal, Expression)>>>()?,
        )
      }
      DatumKind::Nil => constant(Literal::Nil),
      DatumKind::Pair { key, value, .. } => {
        let key = match key {
          Key::Integer(_) | Key::String(_) => Expression {
            kind: constant(Self::key(key)),
            span,
          },
          Key::Symbol(name) => self.quoted_symbol(&name.text, span),
        };

        let value = value
          .as_deref()
          .map(|value| self.quoted(value, level))
          .transpose()?;

        self.tagged(":", span, iter::once(key).chain(value).collect())
      }
      DatumKind::Path { fields, object } => {
        let object = self.quoted(object, level)?;

        let items = iter::once(object)
          .chain(fields.iter().map(|field| self.quoted_symbol(field, span)))
          .collect();

        self.tagged(".", span, items)
      }
      DatumKind::Prefixed { datum, prefix } => {
        self.quoted_prefix(datum, *prefix, level, span)?
      }
      DatumKind::Spread(datum) => {
        let datum = self.quoted(datum, level)?;
        self.tagged("&", span, vec![datum])
      }
      DatumKind::String(segments) => match segments.as_slice() {
        [] => constant(Literal::String(String::new())),
        [Segment::Text(text)] => constant(Literal::String(text.clone())),
        segments => {
          let segments = segments
            .iter()
            .map(|segment| match segment {
              Segment::Hole(datum) => self.quoted(datum, level),
              Segment::Text(text) => Ok(Expression {
                kind: constant(Literal::String(text.clone())),
                span,
              }),
            })
            .collect::<Result<Vec<Expression>>>()?;

          self.tagged("interpolate", span, segments)
        }
      },
      DatumKind::Symbol(name) => self.quoted_symbol(&name.text, span).kind,
    })
  }

  fn quoted_prefix(
    &mut self,
    datum: &Datum,
    prefix: Prefix,
    level: Option<usize>,
    span: Span,
  ) -> Result<ExpressionKind> {
    let (name, level) = match (prefix, level) {
      (Prefix::Quasiquote, level) => {
        ("quasiquote", level.map(|level| level + 1))
      }
      (Prefix::Quote, level) => ("quote", level),
      (Prefix::Splice, Some(0)) => {
        return Self::fail(
          CompileErrorKind::Unexpected {
            text: prefix.text(),
          },
          span,
        );
      }
      (Prefix::Splice, level) => {
        ("unquote-splice", level.map(|level| level - 1))
      }
      (Prefix::Unquote, Some(0)) => return Ok(self.expression(datum).kind),
      (Prefix::Unquote, level) => ("unquote", level.map(|level| level - 1)),
    };

    let datum = self.quoted(datum, level)?;

    Ok(self.tagged(name, span, vec![datum]))
  }

  fn quoted_symbol(&mut self, name: &str, span: Span) -> Expression {
    Expression {
      kind: ExpressionKind::Constant(Literal::Symbol(
        self.resolver.environment.intern(name),
      )),
      span,
    }
  }

  fn record(&mut self, datum: &Datum, expression: &Expression) {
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

    let Some((_, [target, ..])) = self.resolver.core(datum) else {
      return;
    };

    let Ok(names) = target_names(target) else {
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

  fn report(&mut self, error: CompileError) {
    let error = self.locate(error);

    let repeated = error.expansion.is_some()
      && self
        .errors
        .iter()
        .any(|known| known.kind == error.kind && known.span == error.span);

    if !repeated {
      self.errors.push(error);
    }
  }

  fn scoped<T>(
    &mut self,
    variables: BTreeMap<Name, Rc<Variable>>,
    f: impl FnOnce(&mut Self) -> Result<T>,
  ) -> Result<T> {
    self.isolate(self.scope, |this| {
      this.resolver.scopes.push(variables);
      f(this)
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

    let kind = match self.resolver.core(datum) {
      Some((CoreForm::Define, items)) => self.define(items, false, span)?,
      Some((CoreForm::DefineOnce, items)) => self.define(items, true, span)?,
      Some((CoreForm::Export, items)) => self.export(items)?,
      Some((CoreForm::Import, _)) => ExpressionKind::Constant(Literal::Nil),
      Some((CoreForm::Macro, items)) => {
        TemplateChecker::new(&mut self.resolver).templates(items);
        ExpressionKind::Constant(Literal::Nil)
      }
      Some((CoreForm::Struct, items)) => {
        self.structure_definition(items, span)?
      }
      _ => return Ok(self.expression(datum)),
    };

    Ok(Expression { kind, span })
  }

  fn statements<'d>(
    data: Vec<Cow<'d, Datum>>,
    expansion: Option<&Rc<Expansion>>,
  ) -> Vec<Statement<'d>> {
    data
      .into_iter()
      .map(|datum| Statement {
        datum,
        expansion: expansion.cloned(),
      })
      .collect()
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

  fn symbol(&mut self, name: &Name, span: Span) -> Result<ExpressionKind> {
    if matches!(name.text.as_str(), "_" | "else") {
      return Self::fail(
        CompileErrorKind::Reserved {
          word: name.to_string(),
        },
        span,
      );
    }

    match self.resolver.lookup(name) {
      Some(Reference::Binding(binding)) => {
        if self.resolver.functions.len() == 1
          && self.pending.contains(name)
          && matches!(binding, Binding::Global { .. })
        {
          return Self::fail(
            CompileErrorKind::UsedEarly {
              name: name.to_string(),
            },
            span,
          );
        }

        Self::binding(&name.text, binding, span)
      }
      Some(Reference::Variable(variable)) => {
        self.resolver.capture(&variable, span)?;

        Ok(ExpressionKind::Variable(variable))
      }
      None => Self::fail(
        match CoreForm::from_name(&name.text) {
          Some(form) => CompileErrorKind::Malformed {
            usage: form.usage(),
          },
          None => self.resolver.undefined(name),
        },
        span,
      ),
    }
  }

  fn tagged(
    &mut self,
    name: &str,
    span: Span,
    items: Vec<Expression>,
  ) -> ExpressionKind {
    let head = self.quoted_symbol(name, span);

    Self::list(
      iter::once(head)
        .chain(items)
        .map(|item| (Argument::Positional, item))
        .collect(),
    )
  }

  fn tested(
    &mut self,
    form: CoreForm,
    items: &[Datum],
    span: Span,
  ) -> Result<(Expression, Expression)> {
    let Some((test, body)) = items.split_first() else {
      return Self::malformed(form, span);
    };

    Ok((self.expression(test), self.body(body, span)?))
  }

  fn thread(&mut self, items: &[Datum], span: Span) -> Result<ExpressionKind> {
    let Some((value, steps)) = items.split_first() else {
      return Self::malformed(CoreForm::Thread, span);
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

  fn transformer(&mut self, head: &Datum) -> Option<Rc<Transformer>> {
    match &head.kind {
      DatumKind::Path { fields, object } => {
        let ([field], DatumKind::Symbol(name)) =
          (fields.as_slice(), &object.kind)
        else {
          return None;
        };

        let Some(Reference::Binding(Binding::Module(module))) =
          self.resolver.lookup(name)
        else {
          return None;
        };

        let field = Name::from(field.as_str());

        let transformer = self
          .resolver
          .environment
          .namespace(&module)
          .filter(|namespace| namespace.exports.contains(&field))
          .and_then(|namespace| match namespace.bindings.get(&field)? {
            Binding::Macro(transformer) => Some(transformer.clone()),
            Binding::Global { .. }
            | Binding::Host
            | Binding::Module(_)
            | Binding::Structure(_) => None,
          })?;

        self.resolver.occurrence(name, object.span, false);

        self
          .resolver
          .member(&module, &field.text, object, head.span);

        Some(transformer)
      }
      DatumKind::Symbol(name) => {
        let Some(Reference::Binding(Binding::Macro(transformer))) =
          self.resolver.lookup(name)
        else {
          return None;
        };

        self.resolver.occurrence(name, head.span, false);

        Some(transformer)
      }
      _ => None,
    }
  }

  fn try_form(
    &mut self,
    items: &[Datum],
    span: Span,
  ) -> Result<ExpressionKind> {
    let clause = |datum: &Datum, name: &str| match &datum.kind {
      DatumKind::Form(items) => match items.split_first() {
        Some((head, items)) if head.is_keyword(name) => Some(items.to_vec()),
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

  fn unfold<'d>(
    &mut self,
    statements: Vec<Statement<'d>>,
    level: &mut Level,
    defined: &mut BTreeSet<Name>,
  ) -> Vec<Statement<'d>> {
    let statements = self.flatten(statements, defined);

    if let Level::Top(declared) = level {
      for Statement { datum, expansion } in &statements {
        let result = self
          .expanding(expansion.clone(), |this| this.prepare(datum, declared));

        if let Err(error) = result {
          self.report(error);
        }

        if !self.tolerant && !self.failures.is_empty() {
          return Vec::new();
        }
      }
    }

    let mut unfolded = Vec::new();

    for statement in statements {
      if Self::is_shadowed(&statement.datum, defined) {
        unfolded.push(statement);
        continue;
      }

      let result = self.expanding(statement.expansion.clone(), |this| {
        this.expand(&statement.datum)
      });

      match result {
        Err(error) => self.report(error),
        Ok(None) => unfolded.push(statement),
        Ok(Some((expansion, datum))) => {
          let statements =
            Self::statements(vec![Cow::Owned(datum)], Some(&expansion));

          unfolded.extend(self.unfold(statements, level, defined));
        }
      }
    }

    unfolded
  }

  fn update(&mut self, items: &[Datum], span: Span) -> Result<ExpressionKind> {
    let [target, function, arguments @ ..] = items else {
      return Self::malformed(CoreForm::Update, span);
    };

    if let DatumKind::Path { object, .. } = &target.kind
      && !matches!(object.kind, DatumKind::Symbol(_))
    {
      return Self::malformed(CoreForm::Update, target.span);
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

    self.assignment(target, value, CoreForm::Update)
  }

  fn variable_pattern(&self, name: &Name) -> Pattern {
    let variable = self.resolver.scopes.last()[name].clone();

    variable.defined.set(true);

    Pattern::Variable(variable)
  }

  fn variables<'d>(
    &mut self,
    data: impl Iterator<Item = &'d Datum>,
    hoisted: bool,
  ) -> Result<BTreeMap<Name, Rc<Variable>>> {
    let mut names = Names::new();

    for datum in data {
      pattern_names(datum, &mut names)?;
    }

    self.resolver.create(names, hoisted, self.scope)
  }

  fn with_form(
    &mut self,
    items: &[Datum],
    span: Span,
  ) -> Result<ExpressionKind> {
    let Some((object, entries)) = items.split_first() else {
      return Self::malformed(CoreForm::With, span);
    };

    Ok(ExpressionKind::With {
      object: self.expression(object).into(),
      entries: self.entries(
        entries,
        CompileErrorKind::Malformed {
          usage: CoreForm::With.usage(),
        },
      )?,
    })
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn errors() {
    #[track_caller]
    fn case(source: &str, text: &str, message: &str) {
      let module = fy_syntax::parse("foo", source).unwrap();

      let script = Rc::new(Script {
        name: "foo".into(),
        origin: Origin::Main,
        text: source.into(),
      });

      let Err(Failure::Compile(errors)) = compile(
        &script,
        &module,
        Namespace::default(),
        &[],
        &mut TestEnvironment::default(),
      ) else {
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
      "(let (foobar 1) foobra)",
      "foobra",
      "~foobra~ is not defined, did you mean ~foobar~?",
    );
    case(
      "(struct Foo barbar) (fn ((Foo barbra: 1)) 1)",
      "barbra:",
      "~Foo~ has no field ~barbra~, did you mean ~barbar~?",
    );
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
      "(struct Foo a) (struct Foo a b)",
      "Foo",
      "~Foo~ is already defined",
    );
    case(
      "(macro (f))",
      "(macro (f))",
      "expected ~(macro (name pattern ...) body ...)~",
    );
    case(
      "(macro (F) 1)",
      "F",
      "only structs can have capitalized names",
    );
    case("(macro (else) 1)", "else", "~else~ can't be used as a name");
    case(
      "(macro f (g) => 1)",
      "(g) => 1",
      "expected ~(macro (name pattern ...) body ...)~",
    );
    case(
      "(macro (f) 1) (define (f) 1)",
      "f",
      "~f~ is already defined",
    );
    case("(macro (f a a) 1)", "a", "~a~ is already defined");
    case("(macro (f ...) 1)", "...", "~...~ can't be used here");
    case(
      "(macro (f a ... b ...) 1)",
      "...",
      "only one ~...~ is allowed here",
    );
    case(
      "(macro (f a ...) a)",
      "a",
      "~a~ can match several values, follow it with ~...~",
    );
    case("(macro (f a) [a ...])", "...", "~...~ can't be used here");
    case(
      "(macro (f a ...) [(a ...) ...])",
      "...",
      "~...~ can't be used here",
    );
    case("(macro (f) ,1)", ",1", "code can't run in a macro yet");
    case(
      "(macro (f) 1) f",
      "f",
      "~f~ is a macro and can't be used as a value",
    );
    case(
      "(fn () (macro (f) 1))",
      "(macro (f) 1)",
      "~macro~ can only be used at the top of a file",
    );
    case("(macro (f a) 1) (f)", "(f)", "expected ~(f a)~");
    case(
      "(macro f (f) => 1 (f [a]) => a) (f 1)",
      "(f 1)",
      "expected ~(f)~ or ~(f [a])~",
    );
    case("(macro (f) (f)) (f)", "(f)", "macros expand too deeply");
    case("(macro (f) (f) (f)) (f)", "(f)", "macros expand too deeply");
    case(
      "(macro (f) [(f) (f)]) (f)",
      "(f)",
      "macros expand too deeply",
    );
    case(
      "(macro (f a) (f [a])) (f 1)",
      "(f 1)",
      "macros expand too deeply",
    );
    case(
      "(macro (f a) (f (a a))) (f 1)",
      "(f 1)",
      "macros expand to too much code",
    );
    case(
      "(macro (f a ... & [b ...]) [[a b] ...]) (f 1 & [2 3])",
      "(f 1 & [2 3])",
      "values repeated together must have the same length",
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
    for (source, text) in [
      ("(fn (a: a) 1)", "a"),
      ("(fn (a: b b: 1) 1)", "b"),
      ("(fn (a: (fn () b) b: 1) 1)", "b"),
      ("(fn ((when a b) b) 1)", "b"),
      ("(struct Foo a: b b: 1)", "b"),
      ("(match [1] [(when a b) b] => 1)", "b"),
      ("(match 1 (or [a b] [(when a b) b]) => 1)", "b"),
      ("(let ([(when a b) b] 1) 1)", "b"),
      ("(for ([(when a b) b] []) 1)", "b"),
      ("(define [(when a b) b] 1)", "b"),
      ("(fn () (define [(when a b) b] 1) 1)", "b"),
    ] {
      case(
        source,
        text,
        &format!("~{text}~ is used before its definition"),
      );
    }
    for source in [
      "{a: 1 a: 2}",
      "'{a: 1 a: 2}",
      "`{a: 1 a: 2}",
      "(with 1 a: 1 a: 2)",
    ] {
      case(source, "a:", "this key is given more than once");
    }
    case("([1] 2)", "[1]", "lists and maps can't be called");
    case("`{a: ,@[1]}", ",@[1]", "~,@~ can't be used here");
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

      let index =
        analyze(&module, Origin::Main, &mut TestEnvironment::default()).index;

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
      "(define (f) 1) (macro (m a) (let (f f b (f a)) \"{f}{(a f:)}\"))",
      &[
        ("m", SymbolKind::Macro, &[]),
        ("f", SymbolKind::Function, &[36]),
      ],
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
  fn templates() {
    #[track_caller]
    fn case(template: &str, expected: &str) {
      let source =
        format!("(define f 1) (struct Foo x) (macro (m a b ...) {template})");

      let module = fy_syntax::parse("foo", &source).unwrap();

      let index =
        analyze(&module, Origin::Main, &mut TestEnvironment::default()).index;

      let start = source.find(template).unwrap();

      let marks = (start..start + template.len())
        .map(|offset| {
          if index
            .occurrences
            .iter()
            .any(|occurrence| occurrence.span.start == offset)
          {
            '^'
          } else {
            ' '
          }
        })
        .collect::<String>();

      assert_eq!(marks.trim_end(), expected, "{template}");
    }

    case("(f [f {x: f f:} & f] f.x)", " ^  ^     ^ ^     ^  ^");
    case("a b ... f", "        ^");
    case("(let (x f f f) f)", "        ^   ^");
    case("(let (a f b ...) f)", "        ^        ^");
    case("(let f (x f) f)", "");
    case("(let x (x f) f)", "          ^  ^");
    case("(for (x f) f)", "        ^  ^");
    case("(fn (x y: f) f)", "          ^  ^");
    case("(fn (f x: f) f)", "");
    case("(match f f => f _ => f)", "       ^             ^");
    case(
      "(match f (when (Foo x) (= x f)) => f)",
      "       ^        ^           ^      ^",
    );
    case(
      "(try f (catch (or f [f]) => f x => f) (finally f))",
      "     ^                             ^           ^",
    );
    case("(define (x f) f) (x f)", "                    ^");
    case("(when f (define f 1) f)", "      ^");
    case("(define f 1) f", "");
    case("'f `(f ,f ,@f) (quote f)", "        ^   ^");
    case("\"f{f}\"", "   ^");
    case("(: f f) (. f f)", "     ^     ^");
    case(
      "(macro (x f) f) (macro (x) f)",
      "                           ^",
    );
    case("(struct Bar f y: f)", "                 ^");
  }

  #[test]
  fn recovery() {
    let module = fy_syntax::parse("foo", "(fn (x) (+ a (if x)) x b)").unwrap();

    assert_eq!(
      analyze(&module, Origin::Main, &mut TestEnvironment::default())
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
