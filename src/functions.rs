use super::*;

pub fn format(name: &str, source: &str) -> Result<String> {
  Ok(Printer::new(source).print(parse(name, source)?))
}

pub(crate) fn unescape(text: &str) -> Option<(char, usize)> {
  let character = text[1..].chars().next()?;

  let unescaped = match character {
    '"' | '\\' | '{' | '}' => character,
    'n' => '\n',
    'r' => '\r',
    't' => '\t',
    'u' => {
      let (digits, _) = text[2..].strip_prefix('{')?.split_once('}')?;

      if !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
      }

      let character = char::from_u32(u32::from_str_radix(digits, 16).ok()?)?;

      return Some((character, digits.len() + 4));
    }
    _ => return None,
  };

  Some((unescaped, 2))
}

pub(crate) fn parse(name: &str, source: &str) -> Result<Module> {
  let parse = Parse::new(source);

  if parse.errors.is_empty() {
    return Ok(Lowerer::lower(&parse.root()));
  }

  let source = Rc::<str>::from(source);

  Err(
    error::Syntax {
      diagnostics: parse
        .errors
        .iter()
        .map(|error| Diagnostic::new(name, &source, error.span, &error.kind))
        .collect::<Vec<Diagnostic>>(),
    }
    .build(),
  )
}

#[cfg(feature = "cli")]
pub fn run() -> ExitCode {
  if let Err(err) = <Arguments as clap::Parser>::parse().run() {
    if let Error::Syntax { diagnostics, .. } = &err {
      let color =
        io::stderr().is_terminal() && env::var_os("NO_COLOR").is_none();

      for diagnostic in diagnostics {
        eprint!("{}", diagnostic.report(color));
      }

      return ExitCode::FAILURE;
    }

    eprintln!("error: {err}");

    for cause in snafu::ErrorCompat::iter_chain(&err).skip(1) {
      eprintln!("  because: {cause}");
    }

    if let Some(backtrace) = snafu::ErrorCompat::backtrace(&err)
      && backtrace.status() == BacktraceStatus::Captured
    {
      eprintln!("backtrace:");
      eprintln!("{backtrace}");
    }

    return ExitCode::FAILURE;
  }

  ExitCode::SUCCESS
}

pub fn arguments<'scope, const N: usize>(
  arguments: &[Handle<'scope>],
) -> Result<[Handle<'scope>; N]> {
  arguments.try_into().ok().context(error::Arguments {
    actual: arguments.len(),
    expected: N,
  })
}
