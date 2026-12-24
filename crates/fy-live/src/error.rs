use super::*;

#[derive(Debug, Snafu)]
#[snafu(context(suffix(false)), visibility(pub(crate)))]
pub enum Error {
  #[snafu(display("`{path}` doesn't describe a running program"))]
  Address {
    backtrace: Option<Backtrace>,
    path: Utf8PathBuf,
    source: serde_json::Error,
  },
  #[snafu(display("failed to connect to the program at `{path}`"))]
  Connect {
    backtrace: Option<Backtrace>,
    path: Utf8PathBuf,
    source: io::Error,
  },
  #[snafu(display("a running program already uses `{path}`"))]
  InUse {
    backtrace: Option<Backtrace>,
    path: Utf8PathBuf,
  },
  #[snafu(display("failed to listen for connections"))]
  Listen {
    backtrace: Option<Backtrace>,
    source: io::Error,
  },
  #[snafu(display("failed to read `{path}`"))]
  Read {
    backtrace: Option<Backtrace>,
    path: Utf8PathBuf,
    source: io::Error,
  },
  #[snafu(display("`{path}` isn't a recording"))]
  Recording {
    backtrace: Option<Backtrace>,
    path: Utf8PathBuf,
    source: serde_json::Error,
  },
  #[snafu(transparent)]
  Runtime {
    backtrace: Option<Backtrace>,
    source: fy_runtime::Error,
  },
  #[snafu(display("failed to create a secret"))]
  Secret {
    backtrace: Option<Backtrace>,
    source: io::Error,
  },
  #[snafu(display("failed to write `{path}`"))]
  Write {
    backtrace: Option<Backtrace>,
    path: Utf8PathBuf,
    source: io::Error,
  },
}
