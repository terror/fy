use super::*;

#[derive(Debug)]
pub struct Analysis<E> {
  pub errors: Vec<CompileError>,
  pub failures: Vec<(Span, E)>,
  pub index: Index,
  pub namespace: Namespace,
}
