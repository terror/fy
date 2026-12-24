#[derive(Clone, Copy, Debug)]
pub(crate) struct Frame {
  pub(crate) base: usize,
  pub(crate) position: usize,
  pub(crate) prototype: usize,
}
