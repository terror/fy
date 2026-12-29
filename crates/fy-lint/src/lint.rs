use super::*;

mod hidden_builtin;
mod hidden_module;
mod unreachable_code;
mod unused_import;
mod unused_variable;

pub(crate) use {
  hidden_builtin::HiddenBuiltin, hidden_module::HiddenModule,
  unreachable_code::UnreachableCode, unused_import::UnusedImport,
  unused_variable::UnusedVariable,
};

pub(crate) trait Lint: Sync {
  fn is_unnecessary(&self) -> bool {
    false
  }

  fn name(&self) -> &'static str;

  fn run(&self, context: &LintContext) -> Vec<Finding>;
}
