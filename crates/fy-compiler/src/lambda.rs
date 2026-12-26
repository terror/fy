use super::*;

#[derive(Debug)]
pub struct Lambda {
  pub body: Box<Expression>,
  pub(crate) captures: Vec<Rc<Variable>>,
  pub(crate) labels: Vec<LabelParameter>,
  pub(crate) name: String,
  pub(crate) names: Vec<NameId>,
  pub(crate) positional: Vec<Pattern>,
  pub(crate) rest: Option<Pattern>,
}
