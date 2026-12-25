use {
  arguments::Arguments,
  ariadne::{Color, IndexType, Label, Report, ReportKind, Source},
  camino::{Utf8Path, Utf8PathBuf},
  command::Command,
  error::Error,
  functions::{print_error, use_color, vm},
  fy_live::{Call, Client, Event, Request},
  fy_runtime::Vm,
  fy_syntax::{Diagnostic, Parse, SyntaxError, SyntaxErrorKind},
  repl::Repl,
  rustyline::{
    Completer, Editor, ExternalPrinter, Helper, Highlighter, Hinter,
    error::ReadlineError,
    history::DefaultHistory,
    validate::{ValidationContext, ValidationResult, Validator},
  },
  snafu::{Backtrace, IntoError, OptionExt, ResultExt, Snafu, ensure},
  std::{
    backtrace::BacktraceStatus,
    env, fs,
    io::{self, IsTerminal},
    process::ExitCode,
    str::FromStr,
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::{Duration, Instant},
  },
  subcommand::Subcommand,
  terminal::Terminal,
};

pub use functions::run;

mod arguments;
mod command;
mod error;
mod filesystem;
mod functions;
mod repl;
mod subcommand;
mod terminal;

type Result<T = (), E = Error> = std::result::Result<T, E>;
