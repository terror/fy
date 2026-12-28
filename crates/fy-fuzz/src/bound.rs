use super::*;

pub(crate) struct Bound {
  pub(crate) labels: Vec<Option<Value>>,
  pub(crate) positional: Vec<Value>,
  pub(crate) rest: Vec<Value>,
}
