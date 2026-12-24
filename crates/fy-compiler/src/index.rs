use super::*;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Index {
  pub occurrences: Vec<Occurrence>,
  pub symbols: Table<SymbolId, Symbol>,
}
