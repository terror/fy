use super::*;

pub(crate) struct Analyzer;

impl Analyzer {
  pub(crate) const LINTS: &[&dyn Lint] = &[
    &HiddenBuiltin,
    &HiddenModule,
    &UnreachableCode,
    &UnusedImport,
    &UnusedVariable,
  ];

  pub(crate) fn run(context: &LintContext) -> Vec<Warning> {
    let mut warnings = Self::LINTS
      .iter()
      .flat_map(|lint| {
        let unnecessary = lint.is_unnecessary();

        lint.run(context).into_iter().map(move |finding| Warning {
          lint: lint.name(),
          message: finding.message,
          span: finding.span,
          unnecessary,
        })
      })
      .collect::<Vec<Warning>>();

    warnings.sort_by_key(|warning| {
      (warning.span.start, warning.span.end, warning.lint)
    });

    warnings.dedup();

    warnings
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn warnings() {
    let source = "(fn () (let (foo 1) 2)) (match 1 _ => 1 2 => 2) bar";

    assert_eq!(
      test::warnings(source)
        .into_iter()
        .map(|warning| {
          (warning.lint, warning.span.text(source), warning.message)
        })
        .collect::<Vec<(&str, &str, String)>>(),
      [
        ("unused-variable", "foo", "`foo` is never used".into(),),
        ("unreachable-code", "2", "this never runs".into()),
      ]
    );

    let source = "(fn () (let (foo 1) 2)) (if 1)";

    assert_eq!(test::warnings(source), []);

    let source = "(fn () (let (foo 1) 2)) Foo";

    assert_eq!(test::warnings(source), []);
  }
}
