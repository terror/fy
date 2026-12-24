use super::*;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Datum {
  pub(crate) kind: DatumKind,
  pub(crate) span: Span,
}
