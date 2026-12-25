pub(crate) enum ProblemKind {
  Error,
  Lint(&'static str),
  Undefined,
}
