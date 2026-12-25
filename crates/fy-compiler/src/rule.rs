use super::*;

type Result<T = (), E = CompileError> = std::result::Result<T, E>;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Rule {
  pattern: Vec<Datum>,
  pub(crate) template: Vec<Datum>,
}

impl Rule {
  fn bind(
    items: &[Datum],
    depth: usize,
    depths: &mut BTreeMap<Name, usize>,
  ) -> Result {
    if let Some(Datum {
      kind: DatumKind::Ellipsis,
      span,
    }) = items.first()
    {
      return Err(CompileError::new(
        CompileErrorKind::Unexpected { text: "..." },
        *span,
      ));
    }

    let mut repeated = false;

    for (i, item) in items.iter().enumerate() {
      let repeats = matches!(
        items.get(i + 1),
        Some(Datum {
          kind: DatumKind::Ellipsis,
          ..
        })
      );

      if repeats {
        if repeated {
          return Err(CompileError::new(
            CompileErrorKind::MacroRepeat,
            items[i + 1].span,
          ));
        }

        repeated = true;
      }

      Self::bind_datum(item, depth + usize::from(repeats), depths)?;
    }

    Ok(())
  }

  fn bind_datum(
    datum: &Datum,
    depth: usize,
    depths: &mut BTreeMap<Name, usize>,
  ) -> Result {
    let mut name = |name: Name| {
      if name == *"_" || name == *"else" {
        return Ok(());
      }

      if depths.insert(name.clone(), depth).is_some() {
        return Err(CompileError::new(
          CompileErrorKind::Duplicate {
            name: name.to_string(),
          },
          datum.span,
        ));
      }

      Ok(())
    };

    match &datum.kind {
      DatumKind::Accessor(_)
      | DatumKind::Boolean(_)
      | DatumKind::Ellipsis
      | DatumKind::Float(_)
      | DatumKind::Integer(_)
      | DatumKind::Nil => Ok(()),
      DatumKind::Arm { pattern, result } => {
        Self::bind_datum(pattern, depth, depths)?;
        Self::bind_datum(result, depth, depths)
      }
      DatumKind::Form(items)
      | DatumKind::List(items)
      | DatumKind::Map(items) => Self::bind(items, depth, depths),
      DatumKind::Pair { key, value, .. } => match (key, value) {
        (_, Some(value)) => Self::bind_datum(value, depth, depths),
        (Key::Symbol(key), None) => name(key.as_str().into()),
        _ => Ok(()),
      },
      DatumKind::Path { object: datum, .. }
      | DatumKind::Prefixed { datum, .. }
      | DatumKind::Spread(datum) => Self::bind_datum(datum, depth, depths),
      DatumKind::String(segments) => {
        if segments
          .iter()
          .any(|segment| matches!(segment, Segment::Hole(_)))
        {
          return Err(CompileError::new(CompileErrorKind::Pattern, datum.span));
        }

        Ok(())
      }
      DatumKind::Symbol(symbol) => name(symbol.clone()),
    }
  }

  fn check(
    items: &[Datum],
    depth: usize,
    quotes: usize,
    depths: &BTreeMap<Name, usize>,
  ) -> Result {
    items.iter().enumerate().try_for_each(|(i, item)| {
      let repeats = matches!(
        items.get(i + 1),
        Some(Datum {
          kind: DatumKind::Ellipsis,
          ..
        })
      );

      Self::check_datum(item, depth + usize::from(repeats), quotes, depths)
    })
  }

  fn check_datum(
    datum: &Datum,
    depth: usize,
    quotes: usize,
    depths: &BTreeMap<Name, usize>,
  ) -> Result {
    let name = |name: &Name| {
      if depths.get(name).is_some_and(|known| *known > depth) {
        return Err(CompileError::new(
          CompileErrorKind::MacroVariable {
            name: name.to_string(),
          },
          datum.span,
        ));
      }

      Ok(())
    };

    match &datum.kind {
      DatumKind::Accessor(_)
      | DatumKind::Boolean(_)
      | DatumKind::Ellipsis
      | DatumKind::Float(_)
      | DatumKind::Integer(_)
      | DatumKind::Nil => Ok(()),
      DatumKind::Arm { pattern, result } => {
        Self::check_datum(pattern, depth, quotes, depths)?;
        Self::check_datum(result, depth, quotes, depths)
      }
      DatumKind::Form(items)
      | DatumKind::List(items)
      | DatumKind::Map(items) => Self::check(items, depth, quotes, depths),
      DatumKind::Pair { key, value, .. } => match (key, value) {
        (_, Some(value)) => Self::check_datum(value, depth, quotes, depths),
        (Key::Symbol(key), None) => name(&key.as_str().into()),
        _ => Ok(()),
      },
      DatumKind::Path { object: datum, .. } | DatumKind::Spread(datum) => {
        Self::check_datum(datum, depth, quotes, depths)
      }
      DatumKind::Prefixed {
        datum: inner,
        prefix,
      } => {
        let quotes = match prefix {
          Prefix::Quasiquote => quotes + 1,
          Prefix::Quote => quotes,
          Prefix::Splice | Prefix::Unquote => {
            quotes.checked_sub(1).ok_or_else(|| {
              CompileError::new(CompileErrorKind::MacroCode, datum.span)
            })?
          }
        };

        Self::check_datum(inner, depth, quotes, depths)
      }
      DatumKind::String(segments) => {
        segments.iter().try_for_each(|segment| match segment {
          Segment::Hole(datum) => {
            Self::check_datum(datum, depth, quotes, depths)
          }
          Segment::Text(_) => Ok(()),
        })
      }
      DatumKind::Symbol(symbol) => name(symbol),
    }
  }

  fn match_datum(
    pattern: &Datum,
    datum: &Datum,
    fragments: &mut Fragments,
  ) -> bool {
    match (&pattern.kind, &datum.kind) {
      (DatumKind::Symbol(name), _) if *name == *"_" => true,
      (DatumKind::Symbol(name), kind) if *name == *"else" => {
        matches!(kind, DatumKind::Symbol(other) if *other == *"else")
      }
      (DatumKind::Symbol(name), _) => {
        fragments.insert(name.clone(), Fragment::One(datum.clone()));
        true
      }
      (
        DatumKind::Arm { pattern, result },
        DatumKind::Arm {
          pattern: other,
          result: other_result,
        },
      ) => {
        Self::match_datum(pattern, other, fragments)
          && Self::match_datum(result, other_result, fragments)
      }
      (DatumKind::Form(items), DatumKind::Form(others))
      | (DatumKind::List(items), DatumKind::List(others))
      | (DatumKind::Map(items), DatumKind::Map(others)) => {
        Self::match_items(items, others, fragments)
      }
      (
        DatumKind::Pair { key, label, value },
        DatumKind::Pair {
          key: other,
          label: other_label,
          value: other_value,
        },
      ) => {
        key == other
          && match (
            Self::value(key, *label, value.as_deref()),
            Self::value(other, *other_label, other_value.as_deref()),
          ) {
            (Some(value), Some(other)) => {
              Self::match_datum(&value, &other, fragments)
            }
            (None, None) => true,
            _ => false,
          }
      }
      (
        DatumKind::Path { fields, object },
        DatumKind::Path {
          fields: others,
          object: other,
        },
      ) => fields == others && Self::match_datum(object, other, fragments),
      (
        DatumKind::Prefixed { datum, prefix },
        DatumKind::Prefixed {
          datum: other,
          prefix: other_prefix,
        },
      ) => prefix == other_prefix && Self::match_datum(datum, other, fragments),
      (DatumKind::Spread(datum), DatumKind::Spread(other)) => {
        Self::match_datum(datum, other, fragments)
      }
      (kind, other) => kind == other,
    }
  }

  fn match_items(
    patterns: &[Datum],
    items: &[Datum],
    fragments: &mut Fragments,
  ) -> bool {
    let each = |patterns: &[Datum], items: &[Datum], fragments: &mut _| {
      patterns.len() == items.len()
        && patterns
          .iter()
          .zip(items)
          .all(|(pattern, item)| Self::match_datum(pattern, item, fragments))
    };

    let Some(ellipsis) = patterns
      .iter()
      .position(|pattern| pattern.kind == DatumKind::Ellipsis)
    else {
      return each(patterns, items, fragments);
    };

    let (before, after) =
      (&patterns[..ellipsis - 1], &patterns[ellipsis + 1..]);

    let Some(end) = items
      .len()
      .checked_sub(after.len())
      .filter(|end| *end >= before.len())
    else {
      return false;
    };

    let repeated = &patterns[ellipsis - 1];

    let mut names = BTreeMap::new();

    if Self::bind_datum(repeated, 0, &mut names).is_err() {
      return false;
    }

    let mut many = names
      .into_keys()
      .map(|name| (name, Vec::new()))
      .collect::<BTreeMap<Name, Vec<Fragment>>>();

    for item in &items[before.len()..end] {
      let mut fragments = Fragments::new();

      if !Self::match_datum(repeated, item, &mut fragments) {
        return false;
      }

      for (name, fragment) in fragments {
        many.get_mut(&name).unwrap().push(fragment);
      }
    }

    fragments.extend(
      many
        .into_iter()
        .map(|(name, items)| (name, Fragment::Many(items))),
    );

    each(before, &items[..before.len()], fragments)
      && each(after, &items[end..], fragments)
  }

  pub(crate) fn matches(&self, items: &[Datum]) -> Option<Fragments> {
    let mut fragments = Fragments::new();

    Self::match_items(&self.pattern, items, &mut fragments).then_some(fragments)
  }

  pub(crate) fn names(pattern: &[Datum]) -> Vec<Name> {
    let mut depths = BTreeMap::new();

    Self::bind(pattern, 0, &mut depths).ok();

    depths.into_keys().collect()
  }

  pub(crate) fn new(pattern: &[Datum], template: &[Datum]) -> Result<Self> {
    let mut depths = BTreeMap::new();

    Self::bind(pattern, 0, &mut depths)?;

    Self::check(template, 0, 0, &depths)?;

    Ok(Self {
      pattern: pattern.to_vec(),
      template: template.to_vec(),
    })
  }

  pub(crate) fn usage(&self, name: &str) -> String {
    let items = iter::once(name.to_string())
      .chain(self.pattern.iter().map(Datum::to_string))
      .collect::<Vec<String>>()
      .join(" ");

    format!("({items})")
  }

  fn value(key: &Key, span: Span, value: Option<&Datum>) -> Option<Datum> {
    match (key, value) {
      (_, Some(value)) => Some(value.clone()),
      (Key::Symbol(key), None) => Some(Datum {
        kind: DatumKind::Symbol(key.as_str().into()),
        span,
      }),
      _ => None,
    }
  }
}
