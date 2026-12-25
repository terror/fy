use super::*;

pub(crate) struct TemplateChecker<'r, 'a, E: Environment> {
  resolver: &'r mut Resolver<'a, E>,
}

impl<'r, 'a, E: Environment> TemplateChecker<'r, 'a, E> {
  fn all(&mut self, data: &[Datum]) {
    for datum in data {
      self.datum(datum);
    }
  }

  fn arms(&mut self, data: &[Datum]) {
    for datum in data {
      if let DatumKind::Arm { pattern, result } = &datum.kind {
        self.hiding_pattern(pattern, |this| this.datum(result));
      } else {
        self.datum(datum);
      }
    }
  }

  fn bindings(&mut self, bindings: &[&Datum], f: impl FnOnce(&mut Self)) {
    match bindings {
      [] => f(self),
      [name] => self.hiding_pattern(name, f),
      [name, value, bindings @ ..] => {
        self.datum(value);

        self.hiding_pattern(name, |this| {
          grow(|| this.bindings(bindings, f));
        });
      }
    }
  }

  fn body(&mut self, data: &[Datum]) {
    let names = data
      .iter()
      .filter_map(|datum| match self.resolver.core(datum)? {
        (CoreForm::Define | CoreForm::DefineOnce, [target, ..]) => {
          target_names(target).ok()
        }
        _ => None,
      })
      .flatten()
      .collect();

    self.hiding(names, |this| this.all(data));
  }

  fn datum(&mut self, datum: &Datum) {
    grow(|| match &datum.kind {
      DatumKind::Accessor(_)
      | DatumKind::Boolean(_)
      | DatumKind::Ellipsis
      | DatumKind::Float(_)
      | DatumKind::Integer(_)
      | DatumKind::Nil => {}
      DatumKind::Arm { pattern, result } => {
        self.datum(pattern);
        self.datum(result);
      }
      DatumKind::Form(items) => self.form(datum, items),
      DatumKind::List(items) | DatumKind::Map(items) => {
        self.all(items);
      }
      DatumKind::Pair { key, label, value } => match (key, value) {
        (_, Some(value)) => self.datum(value),
        (Key::Symbol(key), None) => {
          self.resolver.occurrence(key, *label, true);
        }
        (Key::Integer(_) | Key::String(_), None) => {}
      },
      DatumKind::Path { fields, object } => {
        self.datum(object);

        if let DatumKind::Symbol(name) = &object.kind
          && let Some(Reference::Binding(Binding::Module(module))) =
            self.resolver.lookup(name)
        {
          self
            .resolver
            .member(&module, &fields[0], object, datum.span);
        }
      }
      DatumKind::Prefixed { datum, prefix } => match prefix {
        Prefix::Quasiquote => self.quoted(datum),
        Prefix::Quote => {}
        Prefix::Splice | Prefix::Unquote => self.datum(datum),
      },
      DatumKind::Spread(datum) => self.datum(datum),
      DatumKind::String(segments) => {
        for segment in segments {
          if let Segment::Hole(datum) = segment {
            self.datum(datum);
          }
        }
      }
      DatumKind::Symbol(name) => {
        self.resolver.occurrence(name, datum.span, false);
      }
    });
  }

  fn form(&mut self, datum: &Datum, items: &[Datum]) {
    match items {
      [
        Datum {
          kind: DatumKind::Symbol(name),
          ..
        },
        _,
        values @ ..,
      ] if name == ":" => return self.all(values),
      [
        Datum {
          kind: DatumKind::Symbol(name),
          ..
        },
        object,
        ..,
      ] if name == "." => return self.datum(object),
      _ => {}
    }

    let Some((form, items)) = self.resolver.core(datum) else {
      return self.all(items);
    };

    match (form, items) {
      (CoreForm::Begin, items) => self.body(items),
      (CoreForm::Define | CoreForm::DefineOnce, [target, body @ ..]) => {
        if let DatumKind::Form(items) = &target.kind
          && is_function(target)
        {
          self.function(&items[1..], body);
        } else {
          self.all(body);
          self.hiding_pattern(target, |_| {});
        }
      }
      (
        CoreForm::Fn,
        [
          Datum {
            kind: DatumKind::Form(parameters),
            ..
          },
          body @ ..,
        ],
      ) => self.function(parameters, body),
      (
        CoreForm::For | CoreForm::Let,
        [
          Datum {
            kind: DatumKind::Form(bindings),
            ..
          },
          body @ ..,
        ],
      ) => self.let_form(bindings, body),
      (CoreForm::Import | CoreForm::Quote, _) => {}
      (
        CoreForm::Let,
        [
          name @ Datum {
            kind: DatumKind::Symbol(_),
            ..
          },
          Datum {
            kind: DatumKind::Form(bindings),
            ..
          },
          body @ ..,
        ],
      ) => self.hiding_pattern(name, |this| this.let_form(bindings, body)),
      (CoreForm::Macro, items) => self.templates(items),
      (CoreForm::Match, [value, arms @ ..]) => {
        self.datum(value);
        self.arms(arms);
      }
      (CoreForm::Struct, [_, fields @ ..]) => {
        for field in fields {
          if let DatumKind::Pair {
            value: Some(value), ..
          } = &field.kind
          {
            self.datum(value);
          }
        }
      }
      (CoreForm::Try, items) => self.try_form(items),
      (
        CoreForm::Unless | CoreForm::When | CoreForm::While,
        [test, body @ ..],
      ) => {
        self.datum(test);
        self.body(body);
      }
      (_, items) => self.all(items),
    }
  }

  fn function(&mut self, parameters: &[Datum], body: &[Datum]) {
    let mut names = Names::new();

    for datum in parameters {
      match &datum.kind {
        DatumKind::Pair {
          key: Key::Symbol(name),
          label,
          ..
        } => names.push((name.clone(), *label)),
        _ => names.extend(Self::pattern_names(slice::from_ref(datum))),
      }
    }

    self.hiding(names, |this| {
      for datum in parameters {
        match &datum.kind {
          DatumKind::Pair {
            value: Some(value), ..
          } => this.datum(value),
          _ => this.pattern(datum),
        }
      }

      this.body(body);
    });
  }

  fn hiding(&mut self, names: Names, f: impl FnOnce(&mut Self)) {
    let function = self.resolver.functions.len() - 1;

    let variables = names
      .into_iter()
      .map(|(name, _)| {
        let id = self.resolver.environment.intern(&name.text);

        (name, Variable::new(id, function, false))
      })
      .collect::<BTreeMap<Name, Rc<Variable>>>();

    let count = self.resolver.scopes.len();

    self.resolver.scopes.push(variables);

    f(self);

    self.resolver.scopes.truncate(count);
  }

  fn hiding_pattern(&mut self, pattern: &Datum, f: impl FnOnce(&mut Self)) {
    self.hiding(Self::pattern_names(slice::from_ref(pattern)), |this| {
      this.pattern(pattern);
      f(this);
    });
  }

  fn let_form(&mut self, bindings: &[Datum], body: &[Datum]) {
    let bindings = bindings
      .iter()
      .filter(|datum| datum.kind != DatumKind::Ellipsis)
      .collect::<Vec<&Datum>>();

    self.bindings(&bindings, |this| this.body(body));
  }

  pub(crate) fn new(resolver: &'r mut Resolver<'a, E>) -> Self {
    Self { resolver }
  }

  fn pattern(&mut self, datum: &Datum) {
    grow(|| match &datum.kind {
      DatumKind::Form(items) => match items.as_slice() {
        [
          Datum {
            kind: DatumKind::Symbol(name),
            ..
          },
          items @ ..,
        ] if name == "or" => self.patterns(items),
        [
          Datum {
            kind: DatumKind::Symbol(name),
            ..
          },
          pattern,
          tests @ ..,
        ] if name == "when" => {
          self.pattern(pattern);
          self.all(tests);
        }
        [head, items @ ..] => {
          self.datum(head);
          self.patterns(items);
        }
        [] => {}
      },
      DatumKind::List(items) | DatumKind::Map(items) => {
        self.patterns(items);
      }
      DatumKind::Pair {
        value: Some(datum), ..
      }
      | DatumKind::Spread(datum) => self.pattern(datum),
      DatumKind::Path { .. } | DatumKind::Symbol(_) => self.datum(datum),
      DatumKind::Accessor(_)
      | DatumKind::Arm { .. }
      | DatumKind::Boolean(_)
      | DatumKind::Ellipsis
      | DatumKind::Float(_)
      | DatumKind::Integer(_)
      | DatumKind::Nil
      | DatumKind::Pair { value: None, .. }
      | DatumKind::Prefixed { .. }
      | DatumKind::String(_) => {}
    });
  }

  fn pattern_names(data: &[Datum]) -> Names {
    let mut names = Names::new();

    for datum in data {
      pattern_names(datum, &mut names).ok();
    }

    names
  }

  fn patterns(&mut self, data: &[Datum]) {
    for datum in data {
      self.pattern(datum);
    }
  }

  fn quoted(&mut self, datum: &Datum) {
    match &datum.kind {
      DatumKind::Form(items) | DatumKind::List(items) => {
        for item in items {
          grow(|| self.quoted(item));
        }
      }
      DatumKind::Prefixed {
        datum,
        prefix: Prefix::Splice | Prefix::Unquote,
      } => self.datum(datum),
      _ => {}
    }
  }

  fn rule(&mut self, pattern: &[Datum], templates: &[Datum]) {
    let names = Rule::names(pattern.get(1..).unwrap_or_default())
      .into_iter()
      .map(|name| (name, Span::default()))
      .collect();

    self.hiding(names, |this| this.body(templates));
  }

  pub(crate) fn templates(&mut self, items: &[Datum]) {
    let Some((target, templates)) = items.split_first() else {
      return;
    };

    if let DatumKind::Form(items) = &target.kind {
      return self.rule(items, templates);
    }

    for datum in templates {
      if let DatumKind::Arm { pattern, result } = &datum.kind
        && let DatumKind::Form(items) = &pattern.kind
      {
        self.rule(items, slice::from_ref(result));
      }
    }
  }

  fn try_form(&mut self, items: &[Datum]) {
    let clause = |datum: &Datum| match &datum.kind {
      DatumKind::Form(items) => matches!(
        items.first(),
        Some(Datum {
          kind: DatumKind::Symbol(name),
          ..
        }) if name == "catch" || name == "finally"
      ),
      _ => false,
    };

    let body = items.iter().position(clause).unwrap_or(items.len());

    self.body(&items[..body]);

    for datum in &items[body..] {
      if let DatumKind::Form(items) = &datum.kind {
        self.arms(&items[1..]);
      }
    }
  }
}
