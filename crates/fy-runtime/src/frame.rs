use super::*;

#[derive(Debug)]
pub(crate) struct Frame {
  pub(crate) base: usize,
  pub(crate) position: usize,
  pub(crate) prototype: Rc<Prototype>,
}
