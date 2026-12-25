use super::*;

pub(crate) fn describe(err: &Error, color: bool) -> String {
  let diagnostics = err.diagnostics();

  if !diagnostics.is_empty() {
    return diagnostics
      .iter()
      .map(|diagnostic| report(diagnostic, color))
      .collect();
  }

  let mut text = format!("error: {err}\n");

  for cause in snafu::ErrorCompat::iter_chain(err).skip(1) {
    writeln!(text, "  because: {cause}").unwrap();
  }

  if let Some(backtrace) = snafu::ErrorCompat::backtrace(err)
    && backtrace.status() == BacktraceStatus::Captured
  {
    writeln!(text, "backtrace:\n{backtrace}").unwrap();
  }

  text
}

pub(crate) fn print_error(err: &Error) {
  io::stderr()
    .write_all(describe(err, use_color()).as_bytes())
    .ok();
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
    if !matches!(err, Error::Reported { .. }) {
      print_error(&err);
    }

    return ExitCode::FAILURE;
  }

  ExitCode::SUCCESS
}

pub(crate) fn use_color() -> bool {
  io::stderr().is_terminal() && env::var_os("NO_COLOR").is_none()
}

pub(crate) fn vm(directory: &Utf8Path) -> Vm {
  let mut vm = Vm::new();

  vm.function("clear", || {
    if io::stdout().is_terminal() {
      io::stdout().write_all(b"\x1b[2J\x1b[H").ok();
    }
  })
  .unwrap();

  vm.raw_function("sleep", |scope, arguments| {
    let [seconds] = fy_runtime::arguments(arguments)?;

    let seconds = scope.extract::<f64>(seconds)?;

    let duration = match Duration::try_from_secs_f64(seconds) {
      Err(error) => return scope.value(Err::<(), _>(error)),
      Ok(duration) => duration,
    };

    let start = Instant::now();

    while let Some(remaining) = duration.checked_sub(start.elapsed()) {
      scope.poll()?;

      thread::sleep(remaining.min(Duration::from_millis(50)));
    }

    scope.value(())
  })
  .unwrap();

  let directory = directory.to_owned();

  vm.loader(move |module| {
    fs::read_to_string(directory.join(format!("{module}.fy")))
      .map_err(|_| fy_runtime::Error::undefined_module(module))
  });

  vm
}
