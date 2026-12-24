use {
  arguments::Arguments,
  ariadne::{Color, IndexType, Label, Report, ReportKind, Source},
  camino::{Utf8Path, Utf8PathBuf},
  error::Error,
  fy_syntax::Diagnostic,
  snafu::{Backtrace, IntoError, ResultExt, Snafu, ensure},
  std::{
    backtrace::BacktraceStatus,
    env, fs,
    io::{self, IsTerminal},
    process::ExitCode,
  },
  subcommand::Subcommand,
};

pub use functions::run;

mod arguments;
mod error;
mod filesystem;
mod functions;
mod subcommand;

type Result<T = (), E = Error> = std::result::Result<T, E>;
