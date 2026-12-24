use super::*;

#[derive(Clone, Debug)]
pub(crate) enum Value {
  Boolean(bool),
  Builtin(String),
  Error(String),
  Float(f64),
  Function(Rc<Closure>),
  Integer(i64),
  List(Vec<Self>),
  Map(Vec<(Self, Self)>),
  Nil,
  String(String),
}

impl Value {
  pub(crate) fn compare(&self, other: &Self) -> Option<Ordering> {
    match (self, other) {
      (Self::Float(a), Self::Float(b)) => a.partial_cmp(b),
      (Self::Float(a), Self::Integer(b)) => {
        Self::compare_mixed(*b, *a).map(Ordering::reverse)
      }
      (Self::Integer(a), Self::Float(b)) => Self::compare_mixed(*a, *b),
      (Self::Integer(a), Self::Integer(b)) => Some(a.cmp(b)),
      _ => None,
    }
  }

  #[expect(clippy::cast_possible_truncation)]
  fn compare_mixed(integer: i64, float: f64) -> Option<Ordering> {
    if float.is_nan() {
      return None;
    }

    let floor = float.floor();

    Some(match i128::from(integer).cmp(&(floor as i128)) {
      Ordering::Equal if float > floor => Ordering::Less,
      ordering => ordering,
    })
  }

  pub(crate) fn equal(&self, other: &Self) -> bool {
    match (self, other) {
      (Self::Boolean(a), Self::Boolean(b)) => a == b,
      (Self::Error(a), Self::Error(b)) | (Self::String(a), Self::String(b)) => {
        a == b
      }
      (Self::List(a), Self::List(b)) => {
        a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.equal(b))
      }
      (Self::Map(a), Self::Map(b)) => {
        a.len() == b.len()
          && a.iter().all(|(key, value)| {
            Self::find(b, key).is_some_and(|other| value.equal(other))
          })
      }
      (Self::Nil, Self::Nil) => true,
      _ => self.compare(other) == Some(Ordering::Equal),
    }
  }

  pub(crate) fn find<'a>(
    entries: &'a [(Self, Self)],
    key: &Self,
  ) -> Option<&'a Self> {
    entries
      .iter()
      .find(|(other, _)| other.equal(key))
      .map(|(_, value)| value)
  }

  pub(crate) fn insert(
    entries: &mut Vec<(Self, Self)>,
    key: Self,
    value: Self,
  ) {
    match entries.iter_mut().find(|(other, _)| other.equal(&key)) {
      Some(entry) => entry.1 = value,
      None => entries.push((key, value)),
    }
  }

  pub(crate) fn is_truthy(&self) -> bool {
    !matches!(self, Self::Boolean(false) | Self::Nil)
  }

  pub(crate) fn kind(&self) -> &'static str {
    match self {
      Self::Boolean(_) => "boolean",
      Self::Builtin(_) | Self::Function(_) => "function",
      Self::Error(_) => "struct",
      Self::Float(_) => "float",
      Self::Integer(_) => "integer",
      Self::List(_) => "list",
      Self::Map(_) => "map",
      Self::Nil => "nil",
      Self::String(_) => "string",
    }
  }

  pub(crate) fn text(&self) -> String {
    match self {
      Self::String(text) => text.clone(),
      value => value.to_string(),
    }
  }

  #[expect(clippy::cast_precision_loss)]
  pub(crate) fn to_float(&self) -> Option<f64> {
    match self {
      Self::Float(value) => Some(*value),
      Self::Integer(value) => Some(*value as f64),
      _ => None,
    }
  }
}

impl Display for Value {
  fn fmt(&self, f: &mut Formatter) -> fmt::Result {
    match self {
      Self::Boolean(value) => write!(f, "{value}"),
      Self::Builtin(name) => write!(f, "<{name}>"),
      Self::Error(message) => {
        write!(f, "(Error {})", Self::String(message.clone()))
      }
      Self::Float(value) if value.is_nan() => write!(f, "+nan"),
      Self::Float(value) if value.is_infinite() => {
        write!(f, "{}inf", if *value > 0.0 { '+' } else { '-' })
      }
      Self::Float(value) => write!(f, "{value:?}"),
      Self::Function(_) => write!(f, "<fn>"),
      Self::Integer(value) => write!(f, "{value}"),
      Self::List(items) => {
        let items = items.iter().map(Self::to_string).collect::<Vec<String>>();

        write!(f, "[{}]", items.join(" "))
      }
      Self::Map(entries) => {
        let entries = entries
          .iter()
          .map(|(key, value)| format!("{}: {value}", key.text()))
          .collect::<Vec<String>>();

        write!(f, "{{{}}}", entries.join(" "))
      }
      Self::Nil => write!(f, "nil"),
      Self::String(text) => {
        write!(f, "\"")?;

        for c in text.chars() {
          match c {
            '\n' => write!(f, "\\n")?,
            '"' | '\\' | '{' => write!(f, "\\{c}")?,
            _ => write!(f, "{c}")?,
          }
        }

        write!(f, "\"")
      }
    }
  }
}
