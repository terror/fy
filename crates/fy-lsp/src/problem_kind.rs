pub(crate) enum ProblemKind {
  Error,
  Lint {
    name: &'static str,
    unnecessary: bool,
  },
  Undefined,
}
