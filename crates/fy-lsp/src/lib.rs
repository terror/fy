use {
  document::Document,
  fy_syntax::{
    Bracket, Edit, Parse, Span, SyntaxElement, SyntaxKind, SyntaxNode, format,
  },
  lsp_types as lsp,
  server::Server,
  std::collections::BTreeMap,
};

mod document;
mod server;

pub type Result<T = (), E = Box<dyn std::error::Error + Send + Sync>> =
  std::result::Result<T, E>;

pub fn run() -> Result {
  Server::run()
}
