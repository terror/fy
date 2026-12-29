use {
  builtin::Builtin,
  document::Document,
  fy_bytecode::{
    ConstantId, GlobalId, Id, Literal, NameId, Origin, Prototype, PrototypeId,
    Structure, StructureId, Table,
  },
  fy_compiler::{
    Analysis, Binding, CompileErrorKind, Environment, Index, Namespace,
    Referent, Symbol, SymbolId, SymbolKind,
  },
  fy_lint::{Level, Levels},
  fy_syntax::{
    Bracket, Datum, DatumKind, Diagnostic, Edit, Key, LineIndex, Mark, Module,
    Note, Parse, Severity, Span, SyntaxElement, SyntaxKind, SyntaxNode,
    SyntaxToken, format,
  },
  ignore::{DirEntry, Walk},
  lsp_types as lsp,
  module_file::ModuleFile,
  module_state::ModuleState,
  options::Options,
  problem::Problem,
  problem_kind::ProblemKind,
  program::Program,
  project::Project,
  quick_fix::QuickFix,
  serde::Deserialize,
  server::Server,
  std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsStr,
    fs, io, iter, mem,
    path::{Path, PathBuf},
    sync::Arc,
  },
  text::Text,
  workspace::Workspace,
};

mod builtin;
mod document;
mod functions;
mod module_file;
mod module_state;
mod options;
mod problem;
mod problem_kind;
mod program;
mod project;
mod quick_fix;
mod server;
mod text;
mod workspace;

pub use functions::check;

pub type Result<T = (), E = Box<dyn std::error::Error + Send + Sync>> =
  std::result::Result<T, E>;

pub fn run() -> Result {
  Server::run()
}
