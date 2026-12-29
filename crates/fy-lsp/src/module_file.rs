use super::*;

pub(crate) struct ModuleFile {
  pub(crate) failure: Option<String>,
  pub(crate) index: Index,
  pub(crate) namespace: Namespace,
  pub(crate) path: Option<PathBuf>,
  pub(crate) source: String,
}

impl ModuleFile {
  pub(crate) fn exported(&self, name: &str) -> Option<&Symbol> {
    self
      .index
      .symbols
      .iter()
      .filter(|symbol| {
        self
          .namespace
          .exports
          .contains(&symbol.name.as_str().into())
      })
      .find(|symbol| {
        symbol.name == name
          || symbol.kind == SymbolKind::Structure
            && name.strip_suffix('?') == Some(&symbol.name)
      })
  }
}
