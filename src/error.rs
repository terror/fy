use super::*;

#[derive(Debug, Snafu)]
#[snafu(context(suffix(false)), visibility(pub(crate)))]
pub(crate) enum Error {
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
  #[snafu(display("failed to read input"))]
  Repl {
    backtrace: Option<Backtrace>,
    source: ReadlineError,
  },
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
