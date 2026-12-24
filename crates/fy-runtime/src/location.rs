use super::*;

pub(crate) struct Location {
  pub(crate) class: Rc<Class>,
  pub(crate) loan: usize,
  pub(crate) projections: Vec<Projection>,
}
