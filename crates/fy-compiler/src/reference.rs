use super::*;

pub(crate) enum Reference {
  Binding(Binding),
  Variable(Rc<Variable>),
}
