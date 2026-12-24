use super::*;

#[derive(Debug, PartialEq)]
pub struct CompileError {
  pub expansions: Vec<Expansion>,
  pub kind: CompileErrorKind,
  pub span: Span,
}

impl CompileError {
  pub(crate) fn new(kind: CompileErrorKind, span: Span) -> Self {
    Self {
      expansions: Vec::new(),
      kind,
      span,
    }
  }

  pub fn notes(&self) -> Vec<String> {
    let mut names = self
      .expansions
      .iter()
      .rev()
      .map(|expansion| expansion.name.as_str())
      .collect::<Vec<&str>>();

    names.dedup();

    names
      .into_iter()
      .map(|name| format!("in the expansion of `{name}`"))
      .collect()
  }
}
