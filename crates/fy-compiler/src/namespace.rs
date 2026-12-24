use super::*;

#[derive(Clone, Debug, Default)]
pub struct Namespace {
  pub bindings: BTreeMap<Name, Binding>,
  pub exports: BTreeSet<Name>,
}
