use super::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Diagnostic {
  message: String,
  name: String,
  source: Rc<str>,
  span: Span,
}

impl Diagnostic {
  pub(crate) fn new(
    name: &str,
    source: &Rc<str>,
    span: Span,
    message: impl Display,
  ) -> Self {
    Self {
      message: message.to_string(),
      name: name.into(),
      source: source.clone(),
      span,
    }
  }

  #[cfg(feature = "cli")]
  pub(crate) fn report(&self, color: bool) -> String {
    let Self {
      message,
      name,
      source,
      span,
    } = self;

    let span = (name.as_str(), span.start..span.end);

    let mut buffer = Vec::new();

    Report::build(ReportKind::Error, span.clone())
      .with_config(
        ariadne::Config::new()
          .with_color(color)
          .with_index_type(IndexType::Byte),
      )
      .with_message(message)
      .with_label(
        Label::new(span)
          .with_color(Color::Red)
          .with_message(message),
      )
      .finish()
      .write((name.as_str(), Source::from(source.as_ref())), &mut buffer)
      .unwrap();

    String::from_utf8(buffer).unwrap()
  }
}

impl Display for Diagnostic {
  fn fmt(&self, f: &mut Formatter) -> fmt::Result {
    let Self {
      message,
      name,
      source,
      span,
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
