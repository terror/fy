use {
  builtin::Builtin,
  document::Document,
  fy_compiler::{
    Analysis, Binding, CompileError, CompileErrorKind, Environment, Index,
    Literal, Namespace, Prototype, Referent, Structure, Symbol, SymbolKind,
  },
  fy_syntax::{
    Bracket, Datum, DatumKind, Edit, Module, Parse, Span, SyntaxElement,
    SyntaxKind, SyntaxNode, SyntaxToken, format,
  },
  lsp_types as lsp,
  module_file::ModuleFile,
  program::Program,
  project::Project,
  server::Server,
  std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
  },
};

mod builtin;
mod document;
mod functions;
mod module_file;
mod program;
mod project;
mod server;

pub type Result<T = (), E = Box<dyn std::error::Error + Send + Sync>> =
  std::result::Result<T, E>;

pub fn run() -> Result {
  Server::run()
}
