use super::*;

type Bindings<'f> = BTreeMap<Name, &'f Fragment>;

type Result<T = (), E = CompileError> = std::result::Result<T, E>;

pub(crate) struct Expander<'a> {
  pub(crate) budget: &'a mut usize,
  pub(crate) mark: Mark,
  pub(crate) span: Span,
}

impl Expander<'_> {
  fn datum(&mut self, datum: &Datum, fragments: &Bindings) -> Result<Datum> {
    grow(|| self.datum_kind(datum, fragments))
  }

  fn datum_kind(
    &mut self,
    datum: &Datum,
    fragments: &Bindings,
  ) -> Result<Datum> {
    self.spend(1)?;

    let kind = match &datum.kind {
      DatumKind::Accessor(_)
      | DatumKind::Boolean(_)
      | DatumKind::Ellipsis
      | DatumKind::Float(_)
      | DatumKind::Integer(_)
      | DatumKind::Nil => datum.kind.clone(),
      DatumKind::Arm { pattern, result } => DatumKind::Arm {
        pattern: self.datum(pattern, fragments)?.into(),
        result: self.datum(result, fragments)?.into(),
      },
      DatumKind::Form(items) => {
        Self::notation(self.span, self.items(items, fragments)?)
      }
      DatumKind::List(items) => DatumKind::List(self.items(items, fragments)?),
      DatumKind::Map(items) => DatumKind::Map(self.items(items, fragments)?),
      DatumKind::Pair { key, value, .. } => DatumKind::Pair {
        key: match key {
          Key::Integer(_) | Key::String(_) => key.clone(),
          Key::Symbol(name) => Key::Symbol(name.mark(self.mark)),
        },
        label: self.span,
        value: match (key, value) {
          (_, Some(value)) => Some(self.datum(value, fragments)?.into()),
          (Key::Symbol(name), None) if fragments.contains_key(name) => {
            Some(self.symbol(name, fragments)?.into())
          }
          _ => None,
        },
      },
      DatumKind::Path { fields, object } => DatumKind::Path {
        fields: fields.clone(),
        object: self.datum(object, fragments)?.into(),
      },
      DatumKind::Prefixed { datum, prefix } => DatumKind::Prefixed {
        datum: self.datum(datum, fragments)?.into(),
        prefix: *prefix,
      },
      DatumKind::Spread(datum) => {
        DatumKind::Spread(self.datum(datum, fragments)?.into())
      }
      DatumKind::String(segments) => DatumKind::String(
        segments
          .iter()
          .map(|segment| {
            Ok(match segment {
              Segment::Hole(datum) => {
                Segment::Hole(self.datum(datum, fragments)?)
              }
              Segment::Text(text) => Segment::Text(text.clone()),
            })
          })
          .collect::<Result<Vec<Segment>>>()?,
      ),
      DatumKind::Symbol(name) => return self.symbol(name, fragments),
    };

    Ok(Datum {
      kind,
      span: self.span,
    })
  }

  fn error(&self, kind: CompileErrorKind) -> CompileError {
    CompileError::new(kind, self.span)
  }
  pub(crate) fn expand(
    &mut self,
    template: &[Datum],
    fragments: &Fragments,
  ) -> Result<Vec<Datum>> {
    let fragments = fragments
      .iter()
      .map(|(name, fragment)| (name.clone(), fragment))
      .collect();

    self.items(template, &fragments)
  }

  fn items(
    &mut self,
    items: &[Datum],
    fragments: &Bindings,
  ) -> Result<Vec<Datum>> {
    let mut expanded = Vec::new();

    let mut items = items.iter().peekable();

    while let Some(item) = items.next() {
      if items
        .peek()
        .is_none_or(|next| next.kind != DatumKind::Ellipsis)
      {
        expanded.push(self.datum(item, fragments)?);
        continue;
      }

      let mut names = BTreeSet::new();

      Self::names(item, &mut names);

      let mut fragments = fragments
        .iter()
        .filter(|(name, _)| names.contains(name))
        .map(|(name, fragment)| (name.clone(), *fragment))
        .collect::<Bindings>();

      let repeated = fragments
        .iter()
        .filter_map(|(name, fragment)| match fragment {
          Fragment::Many(items) => Some((name.clone(), items)),
          Fragment::One(_) => None,
        })
        .collect::<Vec<(Name, &Vec<Fragment>)>>();

      let Some(length) = repeated.first().map(|(_, items)| items.len()) else {
        expanded.push(self.datum(item, &fragments)?);
        continue;
      };

      items.next();

      if repeated.iter().any(|(_, items)| items.len() != length) {
        return Err(self.error(CompileErrorKind::MacroLength));
      }

      for i in 0..length {
        for (name, items) in &repeated {
          fragments.insert(name.clone(), &items[i]);
        }

        expanded.push(self.datum(item, &fragments)?);
      }
    }

    Ok(expanded)
  }

  fn names(datum: &Datum, names: &mut BTreeSet<Name>) {
    match &datum.kind {
      DatumKind::Accessor(_)
      | DatumKind::Boolean(_)
      | DatumKind::Ellipsis
      | DatumKind::Float(_)
      | DatumKind::Integer(_)
      | DatumKind::Nil => {}
      DatumKind::Arm { pattern, result } => {
        Self::names(pattern, names);
        Self::names(result, names);
      }
      DatumKind::Form(items)
      | DatumKind::List(items)
      | DatumKind::Map(items) => {
        for item in items {
          Self::names(item, names);
        }
      }
      DatumKind::Pair { key, value, .. } => match (key, value) {
        (_, Some(value)) => Self::names(value, names),
        (Key::Symbol(key), None) => {
          names.insert(key.clone());
        }
        _ => {}
      },
      DatumKind::Path { object: datum, .. }
      | DatumKind::Prefixed { datum, .. }
      | DatumKind::Spread(datum) => Self::names(datum, names),
      DatumKind::String(segments) => {
        for segment in segments {
          if let Segment::Hole(datum) = segment {
            Self::names(datum, names);
          }
        }
      }
      DatumKind::Symbol(name) => {
        names.insert(name.clone());
      }
    }
  }

  fn notation(span: Span, items: Vec<Datum>) -> DatumKind {
    let symbol = |datum: &Datum| match &datum.kind {
      DatumKind::Symbol(name) => Some(name.clone()),
      _ => None,
    };

    match items.as_slice() {
      [head, key, value] if head.is_keyword(":") => {
        let key = match &key.kind {
          DatumKind::Integer(key) => Some(Key::Integer(*key)),
          DatumKind::String(segments) => match segments.as_slice() {
            [Segment::Text(text)] => Some(Key::String(text.clone())),
            _ => None,
          },
          _ => symbol(key).map(Key::Symbol),
        };

        if let Some(key) = key {
          return DatumKind::Pair {
            key,
            label: span,
            value: Some(value.clone().into()),
          };
        }
      }
      [head, object, fields @ ..]
        if head.is_keyword(".") && !fields.is_empty() =>
      {
        if let Some(fields) = fields
          .iter()
          .map(|field| Some(symbol(field)?.text))
          .collect::<Option<Vec<String>>>()
        {
          return DatumKind::Path {
            fields,
            object: object.clone().into(),
          };
        }
      }
      _ => {}
    }

    DatumKind::Form(items)
  }

  fn spend(&mut self, nodes: usize) -> Result {
    match self.budget.checked_sub(nodes) {
      Some(budget) => {
        *self.budget = budget;
        Ok(())
      }
      None => Err(self.error(CompileErrorKind::MacroSize)),
    }
  }

  fn symbol(&mut self, name: &Name, fragments: &Bindings) -> Result<Datum> {
    match fragments.get(name) {
      Some(Fragment::Many(_)) => {
        Err(self.error(CompileErrorKind::MacroVariable {
          name: name.to_string(),
        }))
      }
      Some(Fragment::One(datum)) => {
        self.spend(datum.measure().size)?;
        Ok(datum.clone())
      }
      None => Ok(Datum {
        kind: DatumKind::Symbol(name.mark(self.mark)),
        span: self.span,
      }),
    }
  }
}
