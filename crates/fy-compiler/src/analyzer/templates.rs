use super::*;

impl<E: Environment> Analyzer<'_, E> {
  fn hiding(&mut self, names: Names, f: impl FnOnce(&mut Self)) {
    let function = self.functions.len() - 1;

    let variables = names
      .into_iter()
      .map(|(name, _)| {
        let id = self.environment.intern(&name.text);

        (name, Variable::new(id, function, false))
      })
      .collect::<BTreeMap<Name, Rc<Variable>>>();

    let count = self.scopes.len();

    self.scopes.push(variables);

    f(self);

    self.scopes.truncate(count);
  }

  fn hiding_pattern(&mut self, pattern: &Datum, f: impl FnOnce(&mut Self)) {
    self.hiding(Self::pattern_names(slice::from_ref(pattern)), |this| {
      this.template_pattern(pattern);
      f(this);
    });
  }

  fn pattern_names(data: &[Datum]) -> Names {
    let mut names = Names::new();

    for datum in data {
      Self::names(datum, &mut names).ok();
    }

    names
  }

  fn template(&mut self, datum: &Datum) {
    grow(|| match &datum.kind {
      DatumKind::Accessor(_)
      | DatumKind::Boolean(_)
      | DatumKind::Ellipsis
      | DatumKind::Float(_)
      | DatumKind::Integer(_)
      | DatumKind::Nil => {}
      DatumKind::Arm { pattern, result } => {
        self.template(pattern);
        self.template(result);
      }
      DatumKind::Form(items) => self.template_form(datum, items),
      DatumKind::List(items) | DatumKind::Map(items) => {
        self.template_all(items);
      }
      DatumKind::Pair { key, label, value } => match (key, value) {
        (_, Some(value)) => self.template(value),
        (Key::Symbol(key), None) => {
          self.occurrence(key, *label, true);
        }
        (Key::Integer(_) | Key::String(_), None) => {}
      },
      DatumKind::Path { fields, object } => {
        self.template(object);

        if let DatumKind::Symbol(name) = &object.kind
          && let Some(Reference::Binding(Binding::Module(module))) =
            self.lookup(name)
        {
          self.member(&module, &fields[0], object, datum.span);
        }
      }
      DatumKind::Prefixed { datum, prefix } => match prefix {
        Prefix::Quasiquote => self.template_quoted(datum),
        Prefix::Quote => {}
        Prefix::Splice | Prefix::Unquote => self.template(datum),
      },
      DatumKind::Spread(datum) => self.template(datum),
      DatumKind::String(segments) => {
        for segment in segments {
          if let Segment::Hole(datum) = segment {
            self.template(datum);
          }
        }
      }
      DatumKind::Symbol(name) => self.occurrence(name, datum.span, false),
    });
  }

  fn template_all(&mut self, data: &[Datum]) {
    for datum in data {
      self.template(datum);
    }
  }

  fn template_arms(&mut self, data: &[Datum]) {
    for datum in data {
      if let DatumKind::Arm { pattern, result } = &datum.kind {
        self.hiding_pattern(pattern, |this| this.template(result));
      } else {
        self.template(datum);
      }
    }
  }

  fn template_bindings(
    &mut self,
    bindings: &[&Datum],
    f: impl FnOnce(&mut Self),
  ) {
    match bindings {
      [] => f(self),
      [name] => self.hiding_pattern(name, f),
      [name, value, bindings @ ..] => {
        self.template(value);

        self.hiding_pattern(name, |this| {
          grow(|| this.template_bindings(bindings, f));
        });
      }
    }
  }

  fn template_body(&mut self, data: &[Datum]) {
    let names = data
      .iter()
      .filter_map(|datum| match self.core(datum)? {
        (CoreForm::Define | CoreForm::DefineOnce, [target, ..]) => {
          Self::target_names(target).ok()
        }
        _ => None,
      })
      .flatten()
      .collect();

    self.hiding(names, |this| this.template_all(data));
  }

  fn template_form(&mut self, datum: &Datum, items: &[Datum]) {
    match items {
      [
        Datum {
          kind: DatumKind::Symbol(name),
          ..
        },
        _,
        values @ ..,
      ] if name == ":" => return self.template_all(values),
      [
        Datum {
          kind: DatumKind::Symbol(name),
          ..
        },
        object,
        ..,
      ] if name == "." => return self.template(object),
      _ => {}
    }

    let Some((form, items)) = self.core(datum) else {
      return self.template_all(items);
    };

    match (form, items) {
      (CoreForm::Begin, items) => self.template_body(items),
      (CoreForm::Define | CoreForm::DefineOnce, [target, body @ ..]) => {
        if let DatumKind::Form(items) = &target.kind
          && Self::is_function(target)
        {
          self.template_function(&items[1..], body);
        } else {
          self.template_all(body);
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
      ) => self.template_function(parameters, body),
      (
        CoreForm::For | CoreForm::Let,
        [
          Datum {
            kind: DatumKind::Form(bindings),
            ..
          },
          body @ ..,
        ],
      ) => self.template_let(bindings, body),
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
      ) => self.hiding_pattern(name, |this| this.template_let(bindings, body)),
      (CoreForm::Macro, items) => self.templates(items),
      (CoreForm::Match, [value, arms @ ..]) => {
        self.template(value);
        self.template_arms(arms);
      }
      (CoreForm::Struct, [_, fields @ ..]) => {
        for field in fields {
          if let DatumKind::Pair {
            value: Some(value), ..
          } = &field.kind
          {
            self.template(value);
          }
        }
      }
      (CoreForm::Try, items) => self.template_try(items),
      (
        CoreForm::Unless | CoreForm::When | CoreForm::While,
        [test, body @ ..],
      ) => {
        self.template(test);
        self.template_body(body);
      }
      (_, items) => self.template_all(items),
    }
  }

  fn template_function(&mut self, parameters: &[Datum], body: &[Datum]) {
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
          } => this.template(value),
          _ => this.template_pattern(datum),
        }
      }

      this.template_body(body);
    });
  }

  fn template_let(&mut self, bindings: &[Datum], body: &[Datum]) {
    let bindings = bindings
      .iter()
      .filter(|datum| datum.kind != DatumKind::Ellipsis)
      .collect::<Vec<&Datum>>();

    self.template_bindings(&bindings, |this| this.template_body(body));
  }

  fn template_pattern(&mut self, datum: &Datum) {
    grow(|| match &datum.kind {
      DatumKind::Form(items) => match items.as_slice() {
        [
          Datum {
            kind: DatumKind::Symbol(name),
            ..
          },
          items @ ..,
        ] if name == "or" => self.template_patterns(items),
        [
          Datum {
            kind: DatumKind::Symbol(name),
            ..
          },
          pattern,
          tests @ ..,
        ] if name == "when" => {
          self.template_pattern(pattern);
          self.template_all(tests);
        }
        [head, items @ ..] => {
          self.template(head);
          self.template_patterns(items);
        }
        [] => {}
      },
      DatumKind::List(items) | DatumKind::Map(items) => {
        self.template_patterns(items);
      }
      DatumKind::Pair {
        value: Some(datum), ..
      }
      | DatumKind::Spread(datum) => self.template_pattern(datum),
      DatumKind::Path { .. } | DatumKind::Symbol(_) => self.template(datum),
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

  fn template_patterns(&mut self, data: &[Datum]) {
    for datum in data {
      self.template_pattern(datum);
    }
  }

  fn template_quoted(&mut self, datum: &Datum) {
    match &datum.kind {
      DatumKind::Form(items) | DatumKind::List(items) => {
        for item in items {
          grow(|| self.template_quoted(item));
        }
      }
      DatumKind::Prefixed {
        datum,
        prefix: Prefix::Splice | Prefix::Unquote,
      } => self.template(datum),
      _ => {}
    }
  }

  fn template_rule(&mut self, pattern: &[Datum], templates: &[Datum]) {
    let names = Rule::names(pattern.get(1..).unwrap_or_default())
      .into_iter()
      .map(|name| (name, Span::default()))
      .collect();

    self.hiding(names, |this| this.template_body(templates));
  }

  fn template_try(&mut self, items: &[Datum]) {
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

    self.template_body(&items[..body]);

    for datum in &items[body..] {
      if let DatumKind::Form(items) = &datum.kind {
        self.template_arms(&items[1..]);
      }
    }
  }

  pub(super) fn templates(&mut self, items: &[Datum]) {
    let Some((target, templates)) = items.split_first() else {
      return;
    };

    if let DatumKind::Form(items) = &target.kind {
      return self.template_rule(items, templates);
    }

    for datum in templates {
      if let DatumKind::Arm { pattern, result } = &datum.kind
        && let DatumKind::Form(items) = &pattern.kind
      {
        self.template_rule(items, slice::from_ref(result));
      }
    }
  }
}
