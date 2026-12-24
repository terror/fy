use super::*;

#[derive(Clone, Debug, Default)]
pub struct Namespace {
  pub bindings: BTreeMap<String, Binding>,
  pub exports: BTreeSet<String>,
}
