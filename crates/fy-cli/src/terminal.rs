use super::*;

pub(crate) struct Terminal {
  color: bool,
  printer: Option<Box<dyn ExternalPrinter + Send>>,
}

impl Terminal {
  pub(crate) fn error(&mut self, error: &Error) -> io::Result<()> {
    self.print(io::stderr(), functions::describe(error, self.color))
  }

  pub(crate) fn new(printer: Option<Box<dyn ExternalPrinter + Send>>) -> Self {
    Self {
      color: use_color(),
      printer,
    }
  }

  pub(crate) fn output(&mut self, text: String) -> io::Result<()> {
    self.print(io::stdout(), text)
  }

  fn print(&mut self, mut stream: impl Write, text: String) -> io::Result<()> {
    match &mut self.printer {
      None => stream.write_all(text.as_bytes()),
      Some(printer) => printer.print(text).map_err(io::Error::other),
    }
  }

  fn report(&mut self, report: &fy_live::Report) -> io::Result<()> {
    let fy_live::Report {
      diagnostics,
      message,
    } = report;

    let text = if diagnostics.is_empty() {
      format!("error: {message}\n")
    } else {
      diagnostics
        .iter()
        .map(|diagnostic| functions::report(diagnostic, self.color))
        .collect()
    };

    self.print(io::stderr(), text)
  }

  pub(crate) fn show(&mut self, event: &Event) -> io::Result<()> {
    match event {
      Event::Begin | Event::Done { .. } => Ok(()),
      Event::Output(text) => self.output(text.clone()),
      Event::Pause { calls, report } => {
        self.report(report)?;

        match calls.first() {
          Some(call) => self.output(format!("paused in {call}, try `:help`\n")),
          None => Ok(()),
        }
      }
      Event::Report(report) => self.report(report),
      Event::Stop { calls, step, total } => match calls.first() {
        Some(call) => {
          let line = call.position.0;

          self.output(format!(
            "step {step} of {total}, {call}\n{line} │ {}\n",
            call.text
          ))
        }
        None => Ok(()),
      },
      Event::Value(value) => self.output(format!("{value}\n")),
    }
  }
}
