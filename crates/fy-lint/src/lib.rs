use {
  analyzer::Analyzer,
  fy_compiler::{
    Analysis, CompileErrorKind, Environment, Expression, ExpressionKind, Index,
    Occurrence, Pattern, Referent, Symbol, SymbolKind,
  },
  fy_syntax::Span,
  lint::{HiddenBuiltin, Lint, UnreachableCode, UnusedImport, UnusedVariable},
  lint_context::LintContext,
  serde::Deserialize,
  std::collections::{BTreeMap, BTreeSet},
};

#[cfg(test)]
use {fy_bytecode::Origin, fy_compiler::analyze, fy_runtime::Vm};

pub use {
  functions::{lints, run},
  level::Level,
  levels::Levels,
  warning::Warning,
};

mod analyzer;
mod functions;
mod level;
mod levels;
mod lint;
mod lint_context;
#[cfg(test)]
mod test;
mod warning;
