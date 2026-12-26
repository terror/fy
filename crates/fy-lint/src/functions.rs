use super::*;

fn is_capitalized(name: &str) -> bool {
  name.starts_with(|c: char| c.is_ascii_uppercase())
}

pub fn lints() -> impl Iterator<Item = &'static str> {
  Analyzer::LINTS.iter().map(|lint| lint.name())
}

pub fn run<E: Environment>(
  module: &Module,
  analysis: &Analysis<E::Error>,
  environment: &E,
) -> Vec<Warning> {
  if analysis.errors.iter().all(|error| {
    matches!(
      &error.kind,
      CompileErrorKind::Undefined { name, .. } if !is_capitalized(name)
    )
  }) {
    let is_builtin = |name: &str| environment.is_builtin(name);

    let context =
      LintContext::new(&analysis.lambda.body, &analysis.index, &is_builtin);

    Allowances::new(module).filter(Analyzer::run(&context))
  } else {
    Vec::new()
  }
}
