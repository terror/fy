#![cfg_attr(not(feature = "cli"), allow(dead_code))]

use {
  bracket::Bracket,
  char_ext::CharExt,
  child::Child,
  class::Class,
  count::Count,
  datum::Datum,
  datum_kind::DatumKind,
  edit::Edit,
  functions::unescape,
  header::Header,
  heap::Heap,
  indexmap::IndexSet,
  key::Key,
  language::Language,
  loan::Loan,
  location::Location,
  lowerer::Lowerer,
  member::Member,
  module::Module,
  native::Native,
  number::Number,
  object::Object,
  parse::Parse,
  parser::Parser,
  position::Position,
  prefix::Prefix,
  printer::Printer,
  projection::Projection,
  rowan::{GreenNode, GreenToken, NodeOrToken, TextRange},
  segment::Segment,
  snafu::{Backtrace, OptionExt, Snafu, ensure},
  std::{
    any::{Any, TypeId, type_name},
    cell::Cell,
    collections::{BTreeMap, VecDeque, btree_map::Entry},
    fmt::{self, Display, Formatter},
    io, iter,
    marker::PhantomData,
    mem,
    num::IntErrorKind,
    rc::{Rc, Weak},
    str::FromStr,
    sync::atomic::{self, AtomicU64},
  },
  syntax_error::SyntaxError,
  syntax_error_kind::SyntaxErrorKind,
  syntax_kind::SyntaxKind,
  tag::Tag,
  unpacked::Unpacked,
  value::Value,
};

#[cfg(feature = "cli")]
use {
  arguments::Arguments,
  ariadne::{Color, IndexType, Label, Report, ReportKind, Source},
  camino::{Utf8Path, Utf8PathBuf},
  document::Document,
  lsp_types as lsp,
  server::Server,
  snafu::{IntoError, ResultExt},
  std::{
    backtrace::BacktraceStatus, env, fs, io::IsTerminal, process::ExitCode,
  },
  subcommand::Subcommand,
};

#[cfg(test)]
use std::panic::{self, AssertUnwindSafe};

pub use {
  config::Config,
  diagnostic::Diagnostic,
  error::Error,
  from_value::FromValue,
  function::Function,
  functions::{arguments, format},
  handle::Handle,
  host_type::HostType,
  into_value::IntoValue,
  kind::Kind,
  method::Method,
  present::Present,
  root::Root,
  scope::Scope,
  span::Span,
  vm::Vm,
};

#[cfg(feature = "cli")]
pub use functions::run;

type GreenElement = NodeOrToken<GreenNode, GreenToken>;
type SyntaxElement = rowan::SyntaxElement<Language>;
type SyntaxNode = rowan::SyntaxNode<Language>;
type SyntaxToken = rowan::SyntaxToken<Language>;

pub type Result<T = (), E = Error> = std::result::Result<T, E>;

#[cfg(feature = "cli")]
mod arguments;
mod bracket;
mod char_ext;
mod child;
mod class;
mod config;
mod count;
mod datum;
mod datum_kind;
mod diagnostic;
#[cfg(feature = "cli")]
mod document;
mod edit;
mod error;
#[cfg(feature = "cli")]
mod filesystem;
mod from_value;
mod function;
mod functions;
mod handle;
mod header;
mod heap;
mod host_type;
mod into_value;
mod key;
mod kind;
mod language;
mod loan;
mod location;
mod lowerer;
mod member;
mod method;
mod module;
mod native;
mod number;
mod object;
mod parse;
mod parser;
mod position;
mod prefix;
mod present;
mod printer;
mod projection;
mod root;
mod scope;
mod segment;
#[cfg(feature = "cli")]
mod server;
mod span;
#[cfg(feature = "cli")]
mod subcommand;
mod syntax_error;
mod syntax_error_kind;
mod syntax_kind;
mod tag;
mod unpacked;
mod value;
mod vm;
