use super::*;

#[derive(Clone, Debug)]
pub(crate) struct Edit {
  pub(crate) span: Span,
  pub(crate) text: String,
}

impl Edit {
  pub(crate) fn apply(&self, source: &str) -> String {
    let Self { span, text } = self;

    format!("{}{text}{}", &source[..span.start], &source[span.end..])
  }
}
