use super::*;

#[derive(Clone, Debug, PartialEq)]
pub enum DatumKind {
  Accessor(String),
  Arm {
    pattern: Box<Datum>,
    result: Box<Datum>,
  },
  Boolean(bool),
  Ellipsis,
  Float(f64),
  Form(Vec<Datum>),
  Integer(i64),
  List(Vec<Datum>),
  Map(Vec<Datum>),
  Nil,
  Pair {
    key: Key,
    label: Span,
    value: Option<Box<Datum>>,
  },
  Path {
    fields: Vec<String>,
    object: Box<Datum>,
  },
  Prefixed {
    datum: Box<Datum>,
    prefix: Prefix,
  },
  Spread(Box<Datum>),
  String(Vec<Segment>),
  Symbol(Name),
}

impl Display for DatumKind {
  fn fmt(&self, f: &mut Formatter) -> fmt::Result {
    let group =
      |f: &mut Formatter, open: char, items: &[Datum], close: char| {
        write!(f, "{open}")?;

        for (i, item) in items.iter().enumerate() {
          if i > 0 {
            write!(f, " ")?;
          }

          write!(f, "{item}")?;
        }

        write!(f, "{close}")
      };

    match self {
      Self::Accessor(name) => write!(f, ".{name}"),
      Self::Arm { pattern, result } => write!(f, "{pattern} => {result}"),
      Self::Boolean(value) => write!(f, "{value}"),
      Self::Ellipsis => write!(f, "..."),
      Self::Float(value) => write!(f, "{value:?}"),
      Self::Form(items) => group(f, '(', items, ')'),
      Self::Integer(value) => write!(f, "{value}"),
      Self::List(items) => group(f, '[', items, ']'),
      Self::Map(items) => group(f, '{', items, '}'),
      Self::Nil => write!(f, "nil"),
      Self::Pair { key, value, .. } => {
        match key {
          Key::Integer(key) => write!(f, "{key}:")?,
          Key::String(key) => write!(f, "{key:?}:")?,
          Key::Symbol(key) => write!(f, "{key}:")?,
        }

        match value {
          Some(value) => write!(f, " {value}"),
          None => Ok(()),
        }
      }
      Self::Path { fields, object } => {
        write!(f, "{object}.{}", fields.join("."))
      }
      Self::Prefixed { datum, prefix } => {
        write!(f, "{}{datum}", prefix.text())
      }
      Self::Spread(datum) => write!(f, "& {datum}"),
      Self::String(segments) => {
        write!(f, "\"")?;

        for segment in segments {
          match segment {
            Segment::Hole(datum) => write!(f, "{{{datum}}}")?,
            Segment::Text(text) => {
              for c in text.chars() {
                match c {
                  '\n' => write!(f, "\\n")?,
                  '"' | '\\' | '{' => write!(f, "\\{c}")?,
                  c => write!(f, "{c}")?,
                }
              }
            }
          }
        }

        write!(f, "\"")
      }
      Self::Symbol(name) => write!(f, "{name}"),
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn display() {
    let source =
      "(a .b 1 2.0 true nil [c & d] {e: f 1: g} h => i j.k 'l \"m{n}\" o ...)";

    assert_eq!(parse("foo", source).unwrap().data[0].to_string(), source);
  }
}
