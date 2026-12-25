use super::*;

#[derive(Debug, PartialEq)]
pub struct CompileError {
  pub expansion: Option<Rc<Expansion>>,
  pub kind: CompileErrorKind,
  pub span: Span,
}

impl CompileError {
  pub(crate) fn new(kind: CompileErrorKind, span: Span) -> Self {
    Self {
      expansion: None,
      kind,
      span,
    }
  }

  pub fn notes(&self) -> Vec<Note> {
    let mut names = iter::successors(self.expansion.as_deref(), |expansion| {
      expansion.outer.as_deref()
    })
    .map(|expansion| expansion.name.as_str())
    .collect::<Vec<&str>>();

    names.dedup();

    names
      .into_iter()
      .map(|name| Note::Expansion { name: name.into() })
      .collect()
  }
}
