use super::*;

#[derive(Debug)]
pub struct Call {
  pub(crate) frame: Frame,
  pub function: String,
  pub(crate) global: Option<GlobalId>,
  pub(crate) index: usize,
  pub name: String,
  pub position: (usize, usize),
  pub restartable: bool,
  pub text: String,
  pub variables: Vec<Variable>,
}
