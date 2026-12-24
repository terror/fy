use super::*;

#[derive(Clone, Debug)]
pub struct Root {
  pub(crate) value: Rc<Cell<Value>>,
  pub(crate) vm: u64,
}
