use super::*;

#[derive(Debug)]
pub struct Program {
  pub defined: BTreeSet<GlobalId>,
  pub definitions: Vec<Definition>,
  pub namespace: Namespace,
  pub prototype: PrototypeId,
}
