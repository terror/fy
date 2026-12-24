#[derive(Clone, Copy)]
pub(crate) struct Replay {
  pub(crate) next: Option<u64>,
  pub(crate) step: Option<u64>,
  pub(crate) total: u64,
}
