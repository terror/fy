use super::*;

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
pub enum Note {
  Call {
    function: String,
    name: String,
    source: Arc<str>,
    span: Span,
  },
  Expansion {
    name: String,
  },
  More,
}

impl Display for Note {
  fn fmt(&self, f: &mut Formatter) -> fmt::Result {
    match self {
      Self::Call {
        function,
        name,
        source,
        span,
      } => {
        let (line, column) = span.position(source);

        if function.is_empty() {
          write!(f, "in a function, ")?;
        } else {
          write!(f, "in `{function}`, ")?;
        }

        write!(f, "reached from {name}:{line}:{column}")
      }
      Self::Expansion { name } => write!(f, "in the expansion of `{name}`"),
      Self::More => write!(f, "and from more calls"),
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn display() {
    #[track_caller]
    fn case(note: Note, expected: &str) {
      assert_eq!(note.to_string(), expected);
    }

    let call = |function: &str| Note::Call {
      function: function.into(),
      name: "foo".into(),
      source: "a\nλ bar".into(),
      span: Span::new(5, 8),
    };

    case(call("baz"), "in `baz`, reached from foo:2:3");
    case(call(""), "in a function, reached from foo:2:3");
    case(
      Note::Expansion { name: "foo".into() },
      "in the expansion of `foo`",
    );
    case(Note::More, "and from more calls");
  }
}
