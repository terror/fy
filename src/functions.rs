use super::*;

pub(crate) fn print_error(err: &Error) {
  let diagnostics = err.diagnostics();

  let color = io::stderr().is_terminal() && env::var_os("NO_COLOR").is_none();

  for diagnostic in diagnostics {
    eprint!("{}", report(diagnostic, color));
  }

  if !diagnostics.is_empty() {
    return;
  }

  eprintln!("error: {err}");

  for cause in snafu::ErrorCompat::iter_chain(err).skip(1) {
    eprintln!("  because: {cause}");
  }

  if let Some(backtrace) = snafu::ErrorCompat::backtrace(err)
    && backtrace.status() == BacktraceStatus::Captured
  {
    eprintln!("backtrace:");
    eprintln!("{backtrace}");
  }
}

pub(crate) fn report(diagnostic: &Diagnostic, color: bool) -> String {
  let Diagnostic {
    message,
    name,
    notes,
    source,
    span,
  } = diagnostic;

  let span = (name.as_str(), span.start..span.end);

  let mut buffer = Vec::new();

  let report = Report::build(ReportKind::Error, span.clone())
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
    );

  notes
    .iter()
    .fold(report, ariadne::ReportBuilder::with_note)
    .finish()
    .write((name.as_str(), Source::from(source.as_ref())), &mut buffer)
    .unwrap();

  String::from_utf8(buffer)
    .unwrap()
    .replacen("Error", "error", 1)
    .replace("│ Note", "│ note")
}

pub fn run() -> ExitCode {
  if let Err(err) = <Arguments as clap::Parser>::parse().run() {
    print_error(&err);

    return ExitCode::FAILURE;
  }

  ExitCode::SUCCESS
}

pub(crate) fn vm(directory: &Utf8Path) -> Vm {
  let mut vm = Vm::new();

  vm.function("clear", || {
    if io::stdout().is_terminal() {
      print!("\x1b[2J\x1b[H");
    }
  })
  .unwrap();

  vm.function("sleep", |seconds: f64| {
    Duration::try_from_secs_f64(seconds).map(thread::sleep)
  })
  .unwrap();

  let directory = directory.to_owned();

  vm.loader(move |module| {
    fs::read_to_string(directory.join(format!("{module}.fy")))
      .map_err(|_| fy_runtime::Error::undefined_module(module))
  });

  vm
}
