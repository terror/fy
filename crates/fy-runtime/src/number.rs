use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Number {
  Float(f64),
  Integer(i64),
}

impl Number {
  pub(crate) fn compare(self, other: Self) -> Option<Ordering> {
    match (self, other) {
      (Self::Float(a), Self::Float(b)) => a.partial_cmp(&b),
      (Self::Float(a), Self::Integer(b)) => {
        Self::compare_mixed(b, a).map(Ordering::reverse)
      }
      (Self::Integer(a), Self::Float(b)) => Self::compare_mixed(a, b),
      (Self::Integer(a), Self::Integer(b)) => Some(a.cmp(&b)),
    }
  }

  fn compare_mixed(integer: i64, float: f64) -> Option<Ordering> {
    if float.is_nan() {
      return None;
    }

    Some(match Self::truncate(float) {
      Some(truncated) => integer
        .cmp(&truncated)
        .then_with(|| 0.0.partial_cmp(&float.fract()).unwrap()),
      None if float > 0.0 => Ordering::Less,
      None => Ordering::Greater,
    })
  }

  #[expect(clippy::cast_precision_loss)]
  pub(crate) fn to_float(self) -> f64 {
    match self {
      Self::Float(value) => value,
      Self::Integer(value) => value as f64,
    }
  }

  #[expect(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
  pub(crate) fn truncate(value: f64) -> Option<i64> {
    const LIMIT: f64 = i64::MIN as f64;

    (LIMIT..-LIMIT)
      .contains(&value)
      .then_some(value.trunc() as i64)
  }
}

impl Display for Number {
  fn fmt(&self, f: &mut Formatter) -> fmt::Result {
    match self {
      Self::Float(value) if value.is_nan() => write!(f, "+nan"),
      Self::Float(value) if value.is_infinite() => {
        write!(f, "{}inf", if *value > 0.0 { "+" } else { "-" })
      }
      Self::Float(value) => write!(f, "{value:?}"),
      Self::Integer(value) => write!(f, "{value}"),
    }
  }
}

impl FromStr for Number {
  type Err = Error;

  fn from_str(text: &str) -> Result<Self> {
    let digits = text.strip_prefix(['+', '-']).unwrap_or(text);

    if !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()) {
      return text
        .parse::<i64>()
        .ok()
        .map(Self::Integer)
        .context(error::NumberRange);
    }

    let value = text
      .parse::<f64>()
      .ok()
      .filter(|_| text.contains(|c: char| c.is_ascii_digit()))
      .context(error::InvalidNumber { text })?;

    ensure!(value.is_finite(), error::NumberRange);

    Ok(Self::Float(value))
  }
}

impl FromValue for Number {
  fn from_value(handle: Handle, scope: &mut Scope) -> Result<Self> {
    scope
      .vm
      .store
      .number(scope.resolve(handle))
      .ok_or_else(|| scope.unexpected_kind(Kind::Number, handle))
  }
}

impl IntoValue for Number {
  fn into_value<'scope>(
    self,
    scope: &mut Scope<'scope, '_>,
  ) -> Result<Handle<'scope>> {
    match self {
      Self::Float(value) => value.into_value(scope),
      Self::Integer(value) => value.into_value(scope),
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn compare() {
    #[track_caller]
    fn case(a: Number, b: Number, expected: Option<Ordering>) {
      assert_eq!(a.compare(b), expected);
      assert_eq!(b.compare(a), expected.map(Ordering::reverse));
    }

    case(
      Number::Integer(i64::MAX),
      Number::Float(9_223_372_036_854_775_808.0),
      Some(Ordering::Less),
    );
    case(
      Number::Integer(-1),
      Number::Float(-1.5),
      Some(Ordering::Greater),
    );
    case(
      Number::Integer(1),
      Number::Float(1.0),
      Some(Ordering::Equal),
    );
    case(
      Number::Integer(0),
      Number::Float(f64::NEG_INFINITY),
      Some(Ordering::Greater),
    );
    case(Number::Integer(0), Number::Float(f64::NAN), None);
  }
}
