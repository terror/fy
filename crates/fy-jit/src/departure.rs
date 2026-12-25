use super::*;

pub(crate) struct Departure {
  pub(crate) address: Address,
  pub(crate) block: Block,
  pub(crate) height: usize,
  pub(crate) saved: HashMap<usize, Value>,
}
