use super::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Discard {
  pub datum: Datum,
  pub target: Option<Span>,
}
