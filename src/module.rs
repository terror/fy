use super::*;

#[derive(Debug)]
pub(crate) struct Module {
  pub(crate) comments: Vec<Span>,
  pub(crate) data: Vec<Datum>,
}
