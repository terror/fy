#[derive(Clone, Debug, PartialEq)]
pub(crate) struct VerifierState {
  pub(crate) handlers: usize,
  pub(crate) stack: usize,
  pub(crate) written: Vec<bool>,
}
