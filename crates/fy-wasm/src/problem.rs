use super::*;

#[derive(Debug, PartialEq, Serialize, Tsify)]
pub struct Problem {
  pub column: usize,
  pub end: usize,
  pub line: usize,
  pub message: String,
  pub start: usize,
}

impl Problem {
  pub(crate) fn from_error(error: &Error) -> Vec<Self> {
    let diagnostics = error.diagnostics();

    if diagnostics.is_empty() {
      return vec![Self {
        column: 0,
        end: 0,
        line: 0,
        message: error.to_string(),
        start: 0,
      }];
    }

    diagnostics.iter().map(Self::new).collect()
  }

  pub(crate) fn new(diagnostic: &Diagnostic) -> Self {
    let Diagnostic {
      message,
      notes,
      source,
      span,
      ..
    } = diagnostic;

    let before = &source[..span.start];

    let line = before.rfind('\n').map_or(0, |newline| newline + 1);

    let start = before.encode_utf16().count();

    Self {
      column: before[line..].chars().count() + 1,
      end: start + span.text(source).encode_utf16().count(),
      line: before.matches('\n').count() + 1,
      message: iter::once(message.clone())
        .chain(notes.iter().map(Note::to_string))
        .collect::<Vec<String>>()
        .join("\n"),
      start,
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn offsets_are_utf_16() {
    assert_eq!(
      check("\"😀\"\n(foo"),
      [Problem {
        column: 1,
        end: 6,
        line: 2,
        message: "`(` is never closed".into(),
        start: 5,
      }]
    );
  }
}
