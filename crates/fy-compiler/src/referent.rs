use super::*;

#[derive(Clone, Debug, PartialEq)]
pub enum Referent {
  Builtin(String),
  Member { module: String, name: String },
  Symbol(SymbolId),
}
