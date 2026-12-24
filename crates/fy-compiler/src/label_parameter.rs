use super::*;

#[derive(Debug)]
pub(crate) struct LabelParameter {
  pub(crate) default: Option<Expression>,
  pub(crate) name: usize,
  pub(crate) variable: Rc<Variable>,
}
