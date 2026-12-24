use super::*;

#[derive(Debug)]
pub struct Variable {
  pub name: String,
  pub(crate) place: Place,
  pub value: String,
}
