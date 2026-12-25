use super::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Datum {
  pub kind: DatumKind,
  pub span: Span,
}

impl Display for Datum {
  fn fmt(&self, f: &mut Formatter) -> fmt::Result {
    write!(f, "{}", self.kind)
  }
}

impl Datum {
  #[must_use]
  pub fn children(&self) -> Vec<&Self> {
    match &self.kind {
      DatumKind::Accessor(_)
      | DatumKind::Boolean(_)
      | DatumKind::Ellipsis
      | DatumKind::Float(_)
      | DatumKind::Integer(_)
      | DatumKind::Nil
      | DatumKind::Pair { value: None, .. }
      | DatumKind::Symbol(_) => Vec::new(),
      DatumKind::Arm { pattern, result } => {
        vec![pattern.as_ref(), result.as_ref()]
      }
      DatumKind::Form(items)
      | DatumKind::List(items)
      | DatumKind::Map(items) => items.iter().collect(),
      DatumKind::Pair {
        value: Some(datum), ..
      }
      | DatumKind::Path { object: datum, .. }
      | DatumKind::Prefixed { datum, .. }
      | DatumKind::Spread(datum) => vec![datum.as_ref()],
      DatumKind::String(segments) => segments
        .iter()
        .filter_map(|segment| match segment {
          Segment::Hole(datum) => Some(datum),
          Segment::Text(_) => None,
        })
        .collect(),
    }
  }

  pub fn is_keyword(&self, text: &str) -> bool {
    matches!(&self.kind, DatumKind::Symbol(name) if name == text)
  }

  #[must_use]
  pub fn measure(&self) -> Measure {
    let Measure { depth, size } = self
      .children()
      .into_iter()
      .map(Self::measure)
      .fold(Measure::default(), |total, child| Measure {
        depth: total.depth.max(child.depth),
        size: total.size + child.size,
      });

    Measure {
      depth: depth + 1,
      size: size + 1,
    }
  }

  pub fn name(&self) -> Option<&Name> {
    match &self.kind {
      DatumKind::Pair {
        key: Key::Symbol(name),
        value: None,
        ..
      }
      | DatumKind::Symbol(name) => Some(name),
      _ => None,
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn is_keyword() {
    #[track_caller]
    fn case(kind: DatumKind, expected: bool) {
      let span = Span::default();

      assert_eq!(Datum { kind, span }.is_keyword("foo"), expected);
    }

    case(DatumKind::Symbol("foo".into()), true);
    case(DatumKind::Symbol(Name::from("foo").mark(Mark(0))), true);
    case(DatumKind::Symbol("bar".into()), false);
    case(DatumKind::Nil, false);
  }

  #[test]
  fn measure() {
    #[track_caller]
    fn case(source: &str, depth: usize, size: usize) {
      assert_eq!(
        parse("foo", source).unwrap().data[0].measure(),
        Measure { depth, size }
      );
    }

    case("foo", 1, 1);
    case("(foo [1 2] & 'bar)", 4, 8);
    case("\"foo{(bar)}\"", 3, 3);
    case("{foo: bar baz:}", 3, 4);
  }

  #[test]
  fn name() {
    let module = parse("foo", "(foo bar: baz: 1 [])").unwrap();

    assert_eq!(
      module.data[0]
        .children()
        .into_iter()
        .map(Datum::name)
        .collect::<Vec<Option<&Name>>>(),
      [Some(&"foo".into()), Some(&"bar".into()), None, None]
    );
  }
}
