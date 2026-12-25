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
  let code = match source.trim_start().strip_prefix(':') {
    None => source,
    Some(command) => match command.split_once(char::is_whitespace) {
      Some(("return", code)) => code,
      _ => return false,
    },
  };

  let errors = Parse::new(code).errors;

  let is_string = |error: &SyntaxError| {
    error.kind == SyntaxErrorKind::UnclosedString
      && error.span.text(code) == "\""
  };

  !errors.iter().any(is_string)
    && errors.iter().any(|error| {
      matches!(
        error.kind,
        SyntaxErrorKind::Unclosed { .. } | SyntaxErrorKind::UnclosedString
      )
    })
}

pub(crate) struct Repl {
  calls: Vec<Call>,
  editor: Editor<ReplHelper, DefaultHistory>,
  events: Receiver<Event>,
  frame: usize,
  requests: Sender<Request>,
  step: u64,
  terminal: Arc<Mutex<Terminal>>,
}

impl Repl {
  fn execute(&mut self, command: Command) -> Result<bool> {
    let request = match command {
      Command::Abort => Request::Abort,
      Command::Back(steps) => Request::Travel(self.step.saturating_sub(steps)),
      Command::Evaluate(source) => Request::Evaluate {
        call: self.calls.get(self.frame).map(|_| self.frame),
        name: "repl".into(),
        source,
      },
      Command::Frame(call) => {
        ensure! {
          call < self.calls.len(),
          error::MissingCall { call },
        }

        self.frame = call;

        return Ok(true);
      }
      Command::Goto(step) => Request::Travel(step),
      Command::Help => {
        return Ok(self.output(format!("{}\n", Command::HELP)));
      }
      Command::Load(path) => Request::Evaluate {
        call: None,
        name: path.to_string(),
        source: filesystem::read_to_string(&path)?,
      },
      Command::Quit => return Ok(false),
      Command::Retry(call) => Request::Retry(call.unwrap_or(self.frame)),
      Command::Return(source) => Request::Return {
        call: self.frame,
        source,
      },
      Command::Stack => return Ok(self.output(self.stack())),
      Command::Step(steps) => Request::Travel(self.step.saturating_add(steps)),
    };

    Ok(self.requests.send(request).is_ok() && self.wait())
  }

  pub(crate) fn new(client: Client) -> Result<Self> {
    let mut editor =
      Editor::<ReplHelper, DefaultHistory>::new().context(error::Repl)?;

    editor.set_helper(Some(ReplHelper));

    let printer = editor
      .create_external_printer()
      .ok()
      .map(|printer| Box::new(printer) as Box<dyn ExternalPrinter + Send>);

    let terminal = Arc::new(Mutex::new(Terminal::new(printer)));

    let Client { events, requests } = client;

    if io::stdin().is_terminal() {
      let requests = requests.clone();

      ctrlc::set_handler(move || {
        requests.send(Request::Interrupt).ok();
      })
      .context(error::Signal)?;
    }

    let (sender, receiver) = mpsc::channel();

    thread::spawn({
      let terminal = terminal.clone();

      move || {
        for event in events {
          if terminal.lock().unwrap().show(&event).is_err()
            || sender.send(event).is_err()
          {
            return;
          }
        }
      }
    });

    Ok(Self {
      calls: Vec::new(),
      editor,
      events: receiver,
      frame: 0,
      requests,
      step: 0,
      terminal,
    })
  }

  fn output(&self, text: String) -> bool {
    self.terminal.lock().unwrap().output(text).is_ok()
  }

  fn receive(&mut self, event: Event) {
    match event {
      Event::Done { paused: false } => self.calls.clear(),
      Event::Pause { calls, .. } => {
        self.calls = calls;
        self.frame = 0;
      }
      Event::Stop { calls, step, .. } => {
        self.calls = calls;
        self.frame = 0;
        self.step = step;
      }
      Event::Begin
      | Event::Done { paused: true }
      | Event::Output(_)
      | Event::Report(_)
      | Event::Value(_) => {}
    }
  }

  pub(crate) fn run(mut self) -> Result {
    loop {
      while let Ok(event) = self.events.try_recv() {
        self.receive(event);
      }

      let prompt = if self.calls.is_empty() {
        "> "
      } else {
        "paused> "
      };

      let line = match self.editor.readline(prompt) {
        Ok(line) => line,
        Err(ReadlineError::Eof) => return Ok(()),
        Err(ReadlineError::Interrupted) => continue,
        Err(source) => return Err(error::Repl.into_error(source)),
      };

      if line.trim().is_empty() {
        continue;
      }

      self
        .editor
        .add_history_entry(line.as_str())
        .context(error::Repl)?;

      while let Ok(event) = self.events.try_recv() {
        self.receive(event);
      }

      let running = line
        .parse()
        .and_then(|command| self.execute(command))
        .unwrap_or_else(|error| {
          self.terminal.lock().unwrap().error(&error).is_ok()
        });

      if !running {
        return Ok(());
      }
    }
  }

  fn stack(&self) -> String {
    let mut stack = String::new();

    for (index, call) in self.calls.iter().enumerate() {
      let marker = if index == self.frame { '*' } else { ' ' };

      writeln!(stack, "{marker} {index} {call}").unwrap();

      for (name, value) in &call.variables {
        writeln!(stack, "      {name} = {value}").unwrap();
      }
    }

    stack
  }

  pub(crate) fn wait(&mut self) -> bool {
    while let Ok(event) = self.events.recv() {
      if event == Event::Begin {
        break;
      }

      self.receive(event);
    }

    while let Ok(event) = self.events.recv() {
      let finished = matches!(
        event,
        Event::Done { .. } | Event::Pause { .. } | Event::Stop { .. }
      );

      self.receive(event);

      if finished {
        return true;
      }
    }

    false
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn incomplete() {
    #[track_caller]
    fn case(source: &str, expected: bool) {
      assert_eq!(is_incomplete(source), expected);
    }

    case("(foo", true);
    case("\"\"\"\nfoo", true);
    case("r#\"foo", true);
    case(":return (foo", true);
    case("(foo)", false);
    case("foo)", false);
    case("(foo \"bar", false);
    case(":load foo\"bar", false);
    assert!(!is_incomplete("foo)"));
  }
}
