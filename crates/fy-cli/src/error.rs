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
  #[snafu(display("failed to make a temporary folder"))]
  Folder {
    backtrace: Option<Backtrace>,
    source: io::Error,
  },
  #[snafu(display("git failed: {message}"))]
  Git {
    backtrace: Option<Backtrace>,
    message: String,
  },
  #[snafu(display("failed to run git"))]
  GitRun {
    backtrace: Option<Backtrace>,
    source: io::Error,
  },
  #[snafu(display("`{commit}` is not the full name of a commit"))]
  InvalidCommit {
    backtrace: Option<Backtrace>,
    commit: String,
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
  #[snafu(display("`{path}` is not from `fy install`, so move it away first"))]
  Occupied {
    backtrace: Option<Backtrace>,
    path: Utf8PathBuf,
  },
  #[snafu(display(
    "`{first}` and `{second}` need different versions of `{name}`, so choose one with `fy add`"
  ))]
  PackageConflict {
    backtrace: Option<Backtrace>,
    first: PackageName,
    name: PackageName,
    second: PackageName,
  },
  #[snafu(display("`{from}` has no `{name}.fy` and no `{name}` folder"))]
  PackageFiles {
    backtrace: Option<Backtrace>,
    from: String,
    name: PackageName,
  },
  #[snafu(transparent)]
  PackageName {
    backtrace: Option<Backtrace>,
    source: PackageNameError,
  },
  #[snafu(display("`{name}` is not in `packages.fy`"))]
  PackageUnknown {
    backtrace: Option<Backtrace>,
    name: PackageName,
  },
  #[snafu(display("`{from}` has no version `{version}`"))]
  PackageVersion {
    backtrace: Option<Backtrace>,
    from: String,
    version: String,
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
