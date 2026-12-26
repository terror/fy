use super::*;

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
pub struct Diagnostic {
  pub lint: Option<String>,
  pub message: String,
  pub name: String,
  pub notes: Vec<Note>,
  pub severity: Severity,
  pub source: Arc<str>,
  pub span: Span,
}

impl Diagnostic {
  #[must_use]
  pub fn lint(self, lint: impl Into<String>) -> Self {
    Self {
      lint: Some(lint.into()),
      ..self
    }
  }

  pub fn new(
    name: &str,
    source: &Arc<str>,
    span: Span,
    message: impl Display,
  ) -> Self {
    Self {
      lint: None,
      message: message.to_string(),
      name: name.into(),
      notes: Vec::new(),
      severity: Severity::Error,
      source: source.clone(),
      span,
    }
  }

  #[must_use]
  pub fn notes(self, notes: Vec<Note>) -> Self {
    Self { notes, ..self }
  }

  #[must_use]
  pub fn severity(self, severity: Severity) -> Self {
    Self { severity, ..self }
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

    let (line, column) = span.position(source);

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
    assert_eq!(
      Diagnostic::new("foo", &"a\rb\r\nbar".into(), Span::new(6, 7), "baz")
        .to_string(),
      "foo:3:2: baz"
    );
  }
}
