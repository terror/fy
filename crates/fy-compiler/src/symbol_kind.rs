#[derive(Clone, Debug, PartialEq)]
pub enum SymbolKind {
  Field,
  Function,
  Imported { module: String },
  Label,
  Macro,
  Module { path: String },
  Structure,
  Variable,
}
