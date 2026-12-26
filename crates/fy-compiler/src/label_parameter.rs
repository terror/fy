use super::*;

#[derive(Debug)]
pub struct LabelParameter {
  pub(crate) default: Option<Expression>,
  pub(crate) name: NameId,
  pub(crate) variable: Rc<Variable>,
}
