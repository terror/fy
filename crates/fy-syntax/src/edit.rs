use super::*;

#[derive(Clone, Debug)]
pub struct Edit {
  pub span: Span,
  pub text: String,
}

impl Edit {
  pub fn apply(&self, source: &str) -> String {
    let Self { span, text } = self;

    format!("{}{text}{}", &source[..span.start], &source[span.end..])
  }

  pub fn apply_all(edits: &[Self], source: &str) -> String {
    let mut output = String::new();

    let mut start = 0;

    for Self { span, text } in edits {
      output.push_str(&source[start..span.start]);
      output.push_str(text);
      start = span.end;
    }

    output.push_str(&source[start..]);

    output
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn apply_all() {
    let edit = |start, end, text: &str| Edit {
      span: Span::new(start, end),
      text: text.into(),
    };

    assert_eq!(
      Edit::apply_all(&[edit(0, 1, "bar"), edit(2, 2, "baz")], "foo"),
      "barobazo"
    );
  }
}
