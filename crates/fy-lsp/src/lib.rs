use {
  builtin::Builtin,
  document::Document,
  fy_compiler::{
    Analysis, Binding, CompileErrorKind, ConstantId, Environment, GlobalId, Id,
    Index, Literal, NameId, Namespace, Origin, Prototype, PrototypeId,
    Referent, Structure, StructureId, Symbol, SymbolId, SymbolKind, Table,
  },
  fy_syntax::{
    Bracket, Datum, DatumKind, Edit, LineIndex, Mark, Module, Note, Parse,
    Span, SyntaxElement, SyntaxKind, SyntaxNode, SyntaxToken, format,
  },
  lsp_types as lsp,
  module_file::ModuleFile,
  module_state::ModuleState,
  program::Program,
  project::Project,
  server::Server,
  std::{
    collections::BTreeMap,
    fs, io, iter,
    path::{Path, PathBuf},
  },
  text::Text,
  workspace::Workspace,
};

mod builtin;
mod document;
mod functions;
mod module_file;
mod module_state;
mod program;
mod project;
mod server;
mod text;
mod workspace;

pub type Result<T = (), E = Box<dyn std::error::Error + Send + Sync>> =
  std::result::Result<T, E>;

pub fn run() -> Result {
  Server::run()
}
