use super::*;

pub(crate) fn report(diagnostic: &Diagnostic, color: bool) -> String {
  let Diagnostic {
    message,
    name,
    source,
    span,
  } = diagnostic;

  let span = (name.as_str(), span.start..span.end);

  let mut buffer = Vec::new();

  Report::build(ReportKind::Error, span.clone())
    .with_config(
      ariadne::Config::new()
        .with_color(color)
        .with_index_type(IndexType::Byte),
    )
    .with_message(message)
    .with_label(
      Label::new(span)
        .with_color(Color::Red)
        .with_message(message),
    )
    .finish()
    .write((name.as_str(), Source::from(source.as_ref())), &mut buffer)
    .unwrap();

  String::from_utf8(buffer)
    .unwrap()
    .replacen("Error", "error", 1)
}

pub fn run() -> ExitCode {
  if let Err(err) = <Arguments as clap::Parser>::parse().run() {
    if let Error::Syntax { diagnostics, .. } = &err {
      let color =
        io::stderr().is_terminal() && env::var_os("NO_COLOR").is_none();

      for diagnostic in diagnostics {
        eprint!("{}", report(diagnostic, color));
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
