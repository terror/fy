use super::*;

#[derive(Default)]
pub(crate) struct Current {
  pub(crate) closed: bool,
  pub(crate) interrupt: Interrupt,
}
