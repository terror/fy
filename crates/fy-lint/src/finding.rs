use super::*;

pub(crate) struct Finding {
  pub(crate) message: String,
  pub(crate) span: Span,
}

impl Finding {
  pub(crate) fn new(span: Span, message: impl Into<String>) -> Self {
    Self {
      message: message.into(),
      span,
    }
  }
}
