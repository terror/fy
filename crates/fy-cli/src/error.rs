use super::*;

#[derive(Debug, Snafu)]
#[snafu(context(suffix(false)), visibility(pub(crate)))]
pub(crate) enum Error {
  #[snafu(display("unknown command `{command}`, try `:help`"))]
  Command {
    backtrace: Option<Backtrace>,
    command: String,
  },
  #[snafu(display("`{argument}` is not the number of a call"))]
  CommandCall {
    argument: String,
    backtrace: Option<Backtrace>,
  },
  #[snafu(display("`{argument}` is not a number of steps"))]
  CommandSteps {
    argument: String,
    backtrace: Option<Backtrace>,
  },
  #[snafu(display("failed to read `{path}`"))]
  FilesystemRead {
    backtrace: Option<Backtrace>,
    path: String,
    source: io::Error,
  },
  #[snafu(display("failed to write `{path}`"))]
  FilesystemWrite {
    backtrace: Option<Backtrace>,
    path: String,
    source: io::Error,
  },
  #[snafu(transparent)]
  Live {
    backtrace: Option<Backtrace>,
    source: fy_live::Error,
  },
  #[snafu(display("there is no call {call}"))]
  MissingCall {
    backtrace: Option<Backtrace>,
    call: usize,
  },
  #[snafu(display("failed to read input"))]
  Repl {
    backtrace: Option<Backtrace>,
    source: ReadlineError,
  },
  #[snafu(display("already reported"))]
  Reported { backtrace: Option<Backtrace> },
  #[snafu(transparent)]
  Runtime {
    backtrace: Option<Backtrace>,
    source: fy_runtime::Error,
  },
  #[snafu(display("language server failed"))]
  Server {
    backtrace: Option<Backtrace>,
    source: Box<dyn std::error::Error + Send + Sync>,
  },
  #[snafu(display("failed to handle interrupts"))]
  Signal {
    backtrace: Option<Backtrace>,
    source: ctrlc::Error,
  },
  #[snafu(display("{}", diagnostics.iter().map(Diagnostic::to_string).collect::<Vec<String>>().join("\n")))]
  Syntax {
    backtrace: Option<Backtrace>,
    diagnostics: Vec<Diagnostic>,
  },
  #[snafu(display("`{path}` is not formatted"))]
  Unformatted {
    backtrace: Option<Backtrace>,
    path: String,
  },
  #[snafu(display("failed to look for files in `{path}`"))]
  Walk {
    backtrace: Option<Backtrace>,
    path: Utf8PathBuf,
    source: ignore::Error,
  },
}

impl Error {
  pub(crate) fn diagnostics(&self) -> &[Diagnostic] {
    match self {
      Self::Runtime { source, .. } => source.diagnostics(),
      Self::Syntax { diagnostics, .. } => diagnostics,
      _ => &[],
    }
  }
}
