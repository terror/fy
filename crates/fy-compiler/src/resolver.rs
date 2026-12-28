use super::*;

pub(crate) struct Resolver<'a, E: Environment> {
  pub(crate) environment: &'a mut E,
  pub(crate) functions: Vec<Vec<Rc<Variable>>>,
  pub(crate) globals: BTreeMap<Name, SymbolId>,
  pub(crate) index: Index,
  pub(crate) namespace: Namespace,
  pub(crate) origin: Origin,
  pub(crate) scopes: Scopes,
  suggestions: BTreeMap<(usize, usize, String), Suggestion>,
}

impl<'a, E: Environment> Resolver<'a, E> {
  fn bound(&self, name: &Name, origin: &Origin) -> Option<Binding> {
    let binding = if *origin == self.origin {
      self.namespace.bindings.get(name).cloned()
    } else {
      match origin {
        Origin::Main | Origin::Prelude => None,
        Origin::Module(module) => self
          .environment
          .namespace(module)
          .and_then(|namespace| namespace.bindings.get(name).cloned()),
      }
    };

    binding.or_else(|| {
      let (mark, name) = name.unmark()?;

      self.bound(&name, self.environment.origin(mark))
    })
  }

  pub(crate) fn capture(
    &mut self,
    variable: &Rc<Variable>,
    span: Span,
  ) -> Result {
    variable.uses.update(|uses| uses + 1);

    let local = variable.function == self.functions.len() - 1;

    if !variable.defined.get() && (local || !variable.hoisted) {
      return Err(CompileError::new(
        CompileErrorKind::UsedEarly {
          name: self.environment.name(variable.name).into(),
        },
        span,
      ));
    }

    if local {
      return Ok(());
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

  pub(crate) fn core<'d>(
    &self,
    datum: &'d Datum,
  ) -> Option<(CoreForm, &'d [Datum])> {
    let DatumKind::Form(items) = &datum.kind else {
      return None;
    };

    let (head, items) = items.split_first()?;

    let DatumKind::Symbol(name) = &head.kind else {
      return None;
    };

    let form = CoreForm::from_name(&name.text)?;

    self.lookup(name).is_none().then_some((form, items))
  }

  pub(crate) fn create(
    &mut self,
    names: Names,
    hoisted: bool,
    scope: Span,
  ) -> Result<BTreeMap<Name, Rc<Variable>>> {
    let mut variables = BTreeMap::new();

    let function = self.functions.len() - 1;

    for (name, span) in names {
      let variable =
        Variable::new(self.environment.intern(&name.text), function, hoisted);

      if name.marks.is_empty() {
        variable.symbol.set(Some(self.index.symbols.push(Symbol {
          definition: Span::new(span.start, span.start + name.text.len()),
          exported: false,
          kind: SymbolKind::Variable,
          name: name.to_string(),
          scope: Some(scope),
          signature: None,
        })));
      }

      if variables.insert(name.clone(), variable).is_some() {
        return Err(CompileError::new(
          CompileErrorKind::Duplicate { name: name.text },
          span,
        ));
      }
    }

    Ok(variables)
  }

  pub(crate) fn exported(
    &mut self,
    module: &str,
    name: &str,
    span: Span,
  ) -> Result<Binding> {
    let namespace = self.environment.import(module).unwrap_or_default();

    if namespace.exports.contains(&name.into()) {
      Ok(namespace.bindings[&name.into()].imported())
    } else {
      Err(CompileError::new(
        Self::not_exported(module, name, &namespace),
        span,
      ))
    }
  }

  pub(crate) fn is_builtin(&self, name: &Name) -> bool {
    self.scopes.get(name).is_none()
      && self.bound(name, &self.origin).is_none()
      && self.environment.is_builtin(&name.text)
  }

  pub(crate) fn is_toplevel(&self) -> bool {
    self.functions.len() == 2
  }

  pub(crate) fn lookup(&self, name: &Name) -> Option<Reference> {
    if let Some(variable) = self.scopes.get(name) {
      return Some(Reference::Variable(variable.clone()));
    }

    self
      .bound(name, &self.origin)
      .or_else(|| self.environment.resolve(&name.text))
      .map(Reference::Binding)
  }

  pub(crate) fn member(
    &mut self,
    module: &str,
    name: &str,
    object: &Datum,
    span: Span,
  ) {
    if object.span.start != span.start
      || matches!(&object.kind, DatumKind::Symbol(name) if !name.marks.is_empty())
    {
      return;
    }

    let start = object.span.end + 1;

    self.index.occurrences.push(Occurrence {
      referent: Referent::Member {
        module: module.into(),
        name: name.into(),
      },
      shorthand: false,
      span: Span::new(start, start + name.len()),
    });
  }

  pub(crate) fn new(
    environment: &'a mut E,
    namespace: Namespace,
    origin: Origin,
  ) -> Self {
    Self {
      environment,
      functions: Vec::new(),
      globals: BTreeMap::new(),
      index: Index::default(),
      namespace,
      origin,
      scopes: Scopes::default(),
      suggestions: BTreeMap::new(),
    }
  }

  pub(crate) fn not_exported(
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

  pub(crate) fn occurrence(
    &mut self,
    name: &Name,
    span: Span,
    shorthand: bool,
  ) {
    if !name.marks.is_empty() {
      return;
    }

    let referent = match self.lookup(name) {
      Some(Reference::Binding(_)) => match self.globals.get(name) {
        Some(symbol) => Referent::Symbol(*symbol),
        None => Referent::Builtin(name.text.clone()),
      },
      Some(Reference::Variable(variable)) => match variable.symbol.get() {
        Some(symbol) => Referent::Symbol(symbol),
        None => return,
      },
      None => return,
    };

    let length = match referent {
      Referent::Symbol(symbol) => self.index.symbols[symbol].name.len(),
      _ => name.text.len(),
    };

    self.index.occurrences.push(Occurrence {
      referent,
      shorthand,
      span: Span::new(span.start, span.start + length),
    });
  }

  pub(crate) fn structure(&mut self, datum: &Datum) -> Result<StructureId> {
    let binding = match &datum.kind {
      DatumKind::Path { fields, object } => match &object.kind {
        DatumKind::Symbol(name)
          if fields.len() == 1
            && let Some(Reference::Binding(Binding::Module(module))) =
              self.lookup(name) =>
        {
          self.occurrence(name, object.span, false);
          self.member(&module, &fields[0], object, datum.span);
          self.exported(&module, &fields[0], datum.span)?
        }
        _ => {
          return Err(CompileError::new(CompileErrorKind::Pattern, datum.span));
        }
      },
      DatumKind::Symbol(name) => {
        self.occurrence(name, datum.span, false);
        match self.lookup(name) {
          Some(Reference::Binding(binding)) => binding,
          Some(Reference::Variable(_)) => {
            return Err(CompileError::new(
              CompileErrorKind::Pattern,
              datum.span,
            ));
          }
          None => {
            return Err(CompileError::new(
              self.undefined(name, datum.span),
              datum.span,
            ));
          }
        }
      }
      _ => {
        return Err(CompileError::new(CompileErrorKind::Pattern, datum.span));
      }
    };

    match binding {
      Binding::Structure(index) => Ok(index),
      _ => Err(CompileError::new(CompileErrorKind::Pattern, datum.span)),
    }
  }

  fn suggestion(&self, name: &str) -> Suggestion {
    let names = self
      .scopes
      .names()
      .chain(self.namespace.bindings.keys())
      .filter(|name| name.marks.is_empty())
      .map(Name::to_string)
      .chain(self.environment.known())
      .chain(CoreForm::ALL.iter().map(|form| form.name().into()));

    Suggestion::closest(name, names)
  }

  pub(crate) fn symbol_global(
    &mut self,
    name: &Name,
    span: Span,
    kind: SymbolKind,
    signature: Option<Span>,
  ) {
    if !name.marks.is_empty() {
      return;
    }

    let symbol = self.index.symbols.push(Symbol {
      definition: span,
      exported: false,
      kind,
      name: name.to_string(),
      scope: None,
      signature,
    });

    self.globals.insert(name.clone(), symbol);
  }

  pub(crate) fn transformer(
    &mut self,
    head: &Datum,
  ) -> Option<Rc<Transformer>> {
    match &head.kind {
      DatumKind::Path { fields, object } => {
        let ([field], DatumKind::Symbol(name)) =
          (fields.as_slice(), &object.kind)
        else {
          return None;
        };

        let Some(Reference::Binding(Binding::Module(module))) =
          self.lookup(name)
        else {
          return None;
        };

        let field = Name::from(field.as_str());

        let transformer = self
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

        self.occurrence(name, object.span, false);

        self.member(&module, &field.text, object, head.span);

        Some(transformer)
      }
      DatumKind::Symbol(name) => {
        let Some(Reference::Binding(Binding::Macro(transformer))) =
          self.lookup(name)
        else {
          return None;
        };

        self.occurrence(name, head.span, false);

        Some(transformer)
      }
      _ => None,
    }
  }

  pub(crate) fn undefined(
    &mut self,
    name: &Name,
    span: Span,
  ) -> CompileErrorKind {
    let key = (span.start, span.end, name.text.clone());

    let suggestion = match self.suggestions.get(&key) {
      Some(suggestion) => suggestion.clone(),
      None => self.suggestion(&name.text),
    };

    self.suggestions.insert(key, suggestion.clone());

    CompileErrorKind::Undefined {
      name: name.to_string(),
      suggestion,
    }
  }
}
