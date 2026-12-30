use {
  arguments::Arguments,
  ariadne::{Color, IndexType, Label, Report, ReportKind, Source},
  camino::{Utf8Path, Utf8PathBuf},
  command::Command,
  commit::Commit,
  error::Error,
  functions::{interrupt, print_error, report, use_color, vm},
  fy_lint::{Level, Levels, lints},
  fy_live::{Call, Client, Event, Request},
  fy_runtime::{Interrupt, Package, Scope, Vm},
  fy_std::Tests,
  fy_syntax::{
    Datum, DatumKind, Diagnostic, Edit, Key, Module, Parse, Segment, Severity,
    Span, SyntaxError, SyntaxErrorKind,
  },
  installation::Installation,
  lint_name::LintName,
  lint_name_error::LintNameError,
  manifest::Manifest,
  package_name::PackageName,
  package_name_error::PackageNameError,
  repl::Repl,
  repository::Repository,
  requirement::Requirement,
  rustyline::{
    Completer, Editor, ExternalPrinter, Helper, Highlighter, Hinter,
    error::ReadlineError,
    history::DefaultHistory,
    validate::{ValidationContext, ValidationResult, Validator},
  },
  semver::Version,
  snafu::{Backtrace, IntoError, OptionExt, ResultExt, Snafu, ensure},
  std::{
    backtrace::BacktraceStatus,
    collections::{BTreeMap, VecDeque},
    env,
    fmt::{self, Display, Formatter, Write as _},
    fs::{self, File},
    io::{self, IsTerminal, Write},
    iter,
    path::Path,
    process::{self, ExitCode, Stdio},
    str::FromStr,
    sync::{
      Arc, Mutex,
      atomic::{self, AtomicBool},
      mpsc::{self, Receiver, Sender},
    },
    thread,
    time::{Duration, Instant},
  },
  subcommand::Subcommand,
  tempfile::{NamedTempFile, TempDir},
  terminal::Terminal,
};

pub use functions::run;

mod arguments;
mod command;
mod commit;
mod error;
mod filesystem;
mod functions;
mod installation;
mod lint_name;
mod lint_name_error;
mod manifest;
mod package_name;
mod package_name_error;
mod repl;
mod repository;
mod requirement;
mod subcommand;
mod terminal;

type Entries = BTreeMap<PackageName, (Requirement, Span)>;
type Problem = (Span, String);
type Result<T = (), E = Error> = std::result::Result<T, E>;
