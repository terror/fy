use super::*;

#[derive(Debug)]
pub struct Analysis<E> {
  pub defined: BTreeSet<GlobalId>,
  pub definitions: Vec<Definition>,
  pub errors: Vec<CompileError>,
  pub failures: Vec<(Span, E)>,
  pub index: Index,
  pub namespace: Namespace,
  pub warnings: Vec<Warning>,
}
