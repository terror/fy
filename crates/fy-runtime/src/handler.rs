use super::*;

#[derive(Debug)]
pub(crate) struct Handler {
  pub(crate) frames: usize,
  pub(crate) height: usize,
  pub(crate) target: Address,
}
