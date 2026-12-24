use super::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Symbol {
  pub definition: Span,
  pub exported: bool,
  pub kind: SymbolKind,
  pub name: String,
  pub scope: Option<Span>,
  pub signature: Option<Span>,
}
