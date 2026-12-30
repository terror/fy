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

pub(crate) fn interrupt() -> Result<Interrupt> {
  let interrupt = Interrupt::default();

  let handled = interrupt.clone();

  let pressed = AtomicBool::new(false);

  ctrlc::set_handler(move || {
    if pressed.swap(true, atomic::Ordering::Relaxed) {
      process::exit(130);
    }

    handled.trigger();
  })
  .context(error::Signal)?;

  Ok(interrupt)
}

fn is_note(line: &str) -> bool {
  line
    .split('\x1b')
    .enumerate()
    .map(|(i, part)| match part.split_once('m') {
      Some((_, text)) if i > 0 => text,
      _ => part,
    })
    .collect::<String>()
    .trim_start()
    .strip_prefix('│')
    .is_some_and(|text| text.trim_start().starts_with("Note"))
}

pub(crate) fn print_error(err: &Error) {
  io::stderr()
    .write_all(describe(err, use_color()).as_bytes())
    .ok();
}

pub(crate) fn report(diagnostic: &Diagnostic, color: bool) -> String {
  let Diagnostic {
    lint,
    message,
    name,
    notes,
    severity,
    source,
    span,
  } = diagnostic;

  let (kind, label_color, from, to) = match severity {
    Severity::Error => (ReportKind::Error, Color::Red, "Error", "error"),
    Severity::Warning => {
      (ReportKind::Warning, Color::Yellow, "Warning", "warning")
    }
  };

  let span = (name.as_str(), span.start..span.end);

  let source = source
    .replace(['\x0b', '\x0c'], " ")
    .replace('\u{85}', "\u{a0}")
    .replace(['\u{2028}', '\u{2029}'], "\u{2003}");

  let mut buffer = Vec::new();

  let message = lint
    .as_ref()
    .map_or_else(|| message.clone(), |lint| format!("{message} [{lint}]"));

  let report = Report::build(kind, span.clone())
    .with_config(
      ariadne::Config::new()
        .with_color(color)
        .with_index_type(IndexType::Byte),
    )
    .with_message(message)
    .with_label(
      Label::new(span)
        .with_color(label_color)
        .with_message(diagnostic.message.clone()),
    );

  notes
    .iter()
    .fold(report, ariadne::ReportBuilder::with_note)
    .finish()
    .write((name.as_str(), Source::from(source)), &mut buffer)
    .unwrap();

  String::from_utf8(buffer)
    .unwrap()
    .replacen(from, to, 1)
    .split_inclusive('\n')
    .map(|line| {
      if is_note(line) {
        line.replacen("Note", "note", 1)
      } else {
        line.into()
      }
    })
    .collect()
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

pub(crate) fn vm(folders: Vec<Utf8PathBuf>, packages: Vec<Package>) -> Vm {
  let mut vm = Vm::new();

  for package in packages {
    vm.package(package);
  }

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

  vm.loader(move |module| {
    let missing = || {
      let package = module
        .split('/')
        .next()
        .unwrap()
        .parse::<PackageName>()
        .ok()
        .filter(|package| {
          folders.iter().any(|folder| {
            Manifest::open(folder)
              .is_ok_and(|manifest| manifest.get(package).is_some())
          })
        });

      match package {
        None => fy_runtime::Error::undefined_module(module),
        Some(package) => fy_runtime::Error::new(format!(
          "package `{package}` is not installed, run `fy install`"
        )),
      }
    };

    folders
      .iter()
      .flat_map(|folder| [folder.clone(), folder.join(Installation::FOLDER)])
      .map(|folder| fs::read_to_string(folder.join(format!("{module}.fy"))))
      .find(|result| {
        !result
          .as_ref()
          .is_err_and(|error| error.kind() == io::ErrorKind::NotFound)
      })
      .ok_or_else(missing)?
      .map_err(|error| fy_runtime::Error::unreadable_module(module, error))
  });

  vm
}

#[cfg(test)]
mod tests {
  use {
    super::*,
    fy_syntax::{Note, Span},
    indoc::indoc,
    pretty_assertions::assert_eq,
  };

  #[test]
  fn reports() {
    let source = "\x0b\x0c\u{85}\u{2028}\u{2029}\nfoo │ Note";

    let start = source.find("foo").unwrap();

    let diagnostic = Diagnostic::new(
      "bar",
      &source.into(),
      Span::new(start, start + 3),
      "Error",
    )
    .notes(vec![Note::More]);

    assert_eq!(
      report(&diagnostic, false),
      indoc! {"
        error: Error
           ╭─[ bar:2:1 ]
           │
         2 │ foo │ Note
           │ ─┬─  
           │  ╰─── Error
           │ 
           │ note: and from more calls
        ───╯
      "}
    );
    assert!(is_note(" \x1b[1m│\x1b[0m \x1b[1mNote\x1b[0m: foo"));
    assert!(is_note(" │     Note: foo"));
  }
}
