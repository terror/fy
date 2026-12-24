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
}
