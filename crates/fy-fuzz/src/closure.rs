use super::*;

#[derive(Debug)]
pub(crate) struct Closure {
  pub(crate) body: Vec<Datum>,
  pub(crate) frame: Rc<Frame>,
  pub(crate) name: String,
  pub(crate) parameters: Vec<Datum>,
}
