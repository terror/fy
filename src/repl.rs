use super::*;

#[derive(Completer, Helper, Highlighter, Hinter)]
struct ReplHelper;

impl Validator for ReplHelper {
  fn validate(
    &self,
    context: &mut ValidationContext,
  ) -> rustyline::Result<ValidationResult> {
    Ok(if is_incomplete(context.input()) {
      ValidationResult::Incomplete
    } else {
      ValidationResult::Valid(None)
    })
  }
}

fn is_incomplete(source: &str) -> bool {
  Parse::new(source).errors.iter().any(|error| {
    matches!(
      error.kind,
      SyntaxErrorKind::Unclosed { .. } | SyntaxErrorKind::UnclosedString
    )
  })
}

pub(crate) fn run() -> Result {
  let mut editor =
    Editor::<ReplHelper, DefaultHistory>::new().context(error::Repl)?;

  editor.set_helper(Some(ReplHelper));

  let mut vm = vm(Utf8Path::new(""));

  loop {
    let line = match editor.readline("> ") {
      Ok(line) => line,
      Err(ReadlineError::Eof) => return Ok(()),
      Err(ReadlineError::Interrupted) => continue,
      Err(source) => return Err(error::Repl.into_error(source)),
    };

    if line.trim().is_empty() {
      continue;
    }

    editor
      .add_history_entry(line.as_str())
      .context(error::Repl)?;

    vm.scope(|scope| match scope.run("repl", &line) {
      Err(error) => print_error(&error.into()),
      Ok(value) if scope.kind(value) == Kind::Nil => {}
      Ok(value) => println!("{}", scope.display(value)),
    });
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn incomplete() {
    assert!(is_incomplete("(foo"));
    assert!(is_incomplete("\"\"\"\nfoo"));
    assert!(!is_incomplete("(foo)"));
    assert!(!is_incomplete("foo)"));
  }
}
