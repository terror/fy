use super::*;

#[derive(Debug)]
pub struct Module {
  pub comments: Vec<Span>,
  pub data: Vec<Datum>,
  pub discards: Vec<Discard>,
}
