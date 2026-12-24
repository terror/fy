use {
  arguments::Arguments,
  ariadne::{Color, IndexType, Label, Report, ReportKind, Source},
  camino::{Utf8Path, Utf8PathBuf},
  error::Error,
  functions::{print_error, vm},
  fy_runtime::{Kind, Vm},
  fy_syntax::{Diagnostic, Parse, SyntaxErrorKind},
  rustyline::{
    Completer, Editor, Helper, Highlighter, Hinter,
    error::ReadlineError,
    history::DefaultHistory,
    validate::{ValidationContext, ValidationResult, Validator},
  },
  snafu::{Backtrace, IntoError, ResultExt, Snafu, ensure},
  std::{
    backtrace::BacktraceStatus,
    env, fs,
    io::{self, IsTerminal},
    process::ExitCode,
    thread,
    time::Duration,
  },
  subcommand::Subcommand,
};

pub use functions::run;

mod arguments;
mod error;
mod filesystem;
mod functions;
mod repl;
mod subcommand;

type Result<T = (), E = Error> = std::result::Result<T, E>;
