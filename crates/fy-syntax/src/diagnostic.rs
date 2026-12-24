use super::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Diagnostic {
  pub message: String,
  pub name: String,
  pub notes: Vec<String>,
  pub source: Rc<str>,
  pub span: Span,
}

impl Diagnostic {
  pub fn new(
    name: &str,
    source: &Rc<str>,
    span: Span,
    message: impl Display,
  ) -> Self {
    Self {
      message: message.to_string(),
      name: name.into(),
      notes: Vec::new(),
      source: source.clone(),
      span,
    }
  }

  #[must_use]
  pub fn notes(self, notes: Vec<String>) -> Self {
    Self { notes, ..self }
  }
}

impl Display for Diagnostic {
  fn fmt(&self, f: &mut Formatter) -> fmt::Result {
    let Self {
      message,
      name,
      source,
      span,
      ..
    } = self;

    let before = &source[..span.start];

    let start = before.rfind('\n').map_or(0, |newline| newline + 1);

    let line = before.matches('\n').count() + 1;

    let column = before[start..].chars().count() + 1;

    write!(f, "{name}:{line}:{column}: {message}")
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn display() {
    assert_eq!(
      Diagnostic::new("foo", &"a\nλ bar".into(), Span::new(5, 8), "baz")
        .to_string(),
      "foo:2:3: baz"
    );
  }
}
