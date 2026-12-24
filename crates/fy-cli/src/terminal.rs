use super::*;

pub(crate) struct Terminal {
  color: bool,
  printer: Option<Box<dyn ExternalPrinter + Send>>,
}

impl Terminal {
  fn error(&mut self, text: String) {
    match &mut self.printer {
      None => eprint!("{text}"),
      Some(printer) => {
        printer.print(text).ok();
      }
    }
  }

  pub(crate) fn new(printer: Option<Box<dyn ExternalPrinter + Send>>) -> Self {
    Self {
      color: use_color(),
      printer,
    }
  }

  fn output(&mut self, text: String) {
    match &mut self.printer {
      None => print!("{text}"),
      Some(printer) => {
        printer.print(text).ok();
      }
    }
  }

  fn report(&mut self, report: &fy_live::Report) {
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

    self.error(text);
  }

  pub(crate) fn show(&mut self, event: &Event) {
    match event {
      Event::Begin | Event::Done { .. } => {}
      Event::Output(text) => self.output(text.clone()),
      Event::Pause { calls, report } => {
        self.report(report);

        if let Some(call) = calls.first() {
          self.output(format!("paused in {call}, try `:help`\n"));
        }
      }
      Event::Report(report) => self.report(report),
      Event::Stop { calls, step, total } => {
        if let Some(call) = calls.first() {
          let line = call.position.0;

          self.output(format!(
            "step {step} of {total}, {call}\n{line} │ {}\n",
            call.text
          ));
        }
      }
      Event::Value(value) => self.output(format!("{value}\n")),
    }
  }
}
