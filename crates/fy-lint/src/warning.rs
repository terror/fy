use super::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Warning {
  pub lint: &'static str,
  pub message: String,
  pub span: Span,
  pub unnecessary: bool,
}
