use super::*;

#[derive(Clone, Debug)]
pub(crate) enum Value {
  Accessor(String),
  Boolean(bool),
  Builtin(String),
  Constructor(Rc<Structure>),
  Float(f64),
  Function(Rc<Closure>),
  Instance(Rc<Structure>, Vec<Self>),
  Integer(i64),
  List(Vec<Self>),
  Map(Vec<(Self, Self)>),
  Nil,
  Predicate(Rc<Structure>),
  String(String),
  Symbol(String),
}

impl Value {
  const MAX_TEXT: usize = 200;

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
      (Self::Constructor(a), Self::Constructor(b))
      | (Self::Predicate(a), Self::Predicate(b)) => Rc::ptr_eq(a, b),
      (Self::Function(a), Self::Function(b)) => Rc::ptr_eq(a, b),
      (Self::Accessor(a), Self::Accessor(b))
      | (Self::Builtin(a), Self::Builtin(b))
      | (Self::String(a), Self::String(b))
      | (Self::Symbol(a), Self::Symbol(b)) => a == b,
      (Self::Instance(a, fields), Self::Instance(b, others)) => {
        a.name == b.name && fields.iter().zip(others).all(|(a, b)| a.equal(b))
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

  pub(crate) fn error(message: String) -> Self {
    let structure = Structure {
      fields: vec!["message".into()],
      frame: Rc::default(),
      labels: Vec::new(),
      name: "Error".into(),
    };

    Self::Instance(Rc::new(structure), vec![Self::String(message)])
  }

  pub(crate) fn excerpt(&self) -> String {
    Self::shorten(self.to_string())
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

  pub(crate) fn is_nested_nan(&self) -> bool {
    let is_nan = |value: &Self| match value {
      Self::Float(value) => value.is_nan(),
      value => value.is_nested_nan(),
    };

    match self {
      Self::Instance(_, values) | Self::List(values) => {
        values.iter().any(is_nan)
      }
      Self::Map(entries) => entries
        .iter()
        .any(|(key, value)| is_nan(key) || is_nan(value)),
      _ => false,
    }
  }

  pub(crate) fn is_truthy(&self) -> bool {
    !matches!(self, Self::Boolean(false) | Self::Nil)
  }

  pub(crate) fn kind(&self) -> &'static str {
    match self {
      Self::Boolean(_) => "boolean",
      Self::Accessor(_)
      | Self::Builtin(_)
      | Self::Constructor(_)
      | Self::Function(_)
      | Self::Predicate(_) => "function",
      Self::Instance(..) => "struct",
      Self::Float(_) => "float",
      Self::Integer(_) => "integer",
      Self::List(_) => "list",
      Self::Map(_) => "map",
      Self::Nil => "nil",
      Self::String(_) => "string",
      Self::Symbol(_) => "symbol",
    }
  }

  pub(crate) fn shorten(text: String) -> String {
    if text.len() <= Self::MAX_TEXT {
      text
    } else {
      format!("{}...", &text[..text.floor_char_boundary(Self::MAX_TEXT)])
    }
  }

  pub(crate) fn size(&self) -> usize {
    match self {
      Self::Accessor(_)
      | Self::Boolean(_)
      | Self::Builtin(_)
      | Self::Constructor(_)
      | Self::Float(_)
      | Self::Function(_)
      | Self::Integer(_)
      | Self::Nil
      | Self::Predicate(_)
      | Self::Symbol(_) => 1,
      Self::Instance(_, values) | Self::List(values) => {
        1 + values.iter().map(Self::size).sum::<usize>()
      }
      Self::Map(entries) => {
        1 + entries
          .iter()
          .map(|(key, value)| key.size() + value.size())
          .sum::<usize>()
      }
      Self::String(text) => 1 + text.len(),
    }
  }

  pub(crate) fn text(&self) -> String {
    match self {
      Self::String(text) => text.clone(),
      value => value.to_string(),
    }
  }

  pub(crate) fn texts(texts: Vec<String>) -> Self {
    Self::List(texts.into_iter().map(Self::String).collect())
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
      Self::Accessor(name) => write!(f, ".{name}"),
      Self::Boolean(value) => write!(f, "{value}"),
      Self::Builtin(name) => write!(f, "<{name}>"),
      Self::Float(value) if value.is_nan() => write!(f, "+nan"),
      Self::Float(value) if value.is_infinite() => {
        write!(f, "{}inf", if *value > 0.0 { '+' } else { '-' })
      }
      Self::Float(value) => write!(f, "{value:?}"),
      Self::Constructor(structure) => write!(f, "{}", structure.name),
      Self::Function(closure) if closure.name.is_empty() => write!(f, "<fn>"),
      Self::Function(closure) => write!(f, "<{}>", closure.name),
      Self::Instance(structure, fields) if fields.is_empty() => {
        write!(f, "{}", structure.name)
      }
      Self::Instance(structure, fields) => {
        write!(f, "({}", structure.name)?;

        for (index, (name, value)) in
          structure.fields.iter().zip(fields).enumerate()
        {
          if index < structure.positional() {
            write!(f, " {value}")?;
          } else {
            write!(f, " {name}: {value}")?;
          }
        }

        write!(f, ")")
      }
      Self::Predicate(structure) => write!(f, "<{}?>", structure.name),
      Self::Integer(value) => write!(f, "{value}"),
      Self::List(items) => {
        let items = items.iter().map(Self::to_string).collect::<Vec<String>>();

        write!(f, "[{}]", items.join(" "))
      }
      Self::Map(entries) => {
        let entries = entries
          .iter()
          .map(|(key, value)| match key {
            Self::String(name) if !name.contains(' ') => {
              format!("{name}: {value}")
            }
            key => format!("{key}: {value}"),
          })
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
      Self::Symbol(name) => write!(f, "{name}"),
    }
  }
}
