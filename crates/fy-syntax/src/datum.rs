use super::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Datum {
  pub kind: DatumKind,
  pub span: Span,
}
