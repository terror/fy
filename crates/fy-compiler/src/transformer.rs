use super::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Transformer {
  pub(crate) name: String,
  pub(crate) origin: Origin,
  pub(crate) rules: Vec<Rule>,
}
