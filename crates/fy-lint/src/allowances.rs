use super::*;

pub(crate) struct Allowances {
  rules: Vec<(Span, BTreeSet<String>)>,
}

impl Allowances {
  fn allows(&self, warning: &Warning) -> bool {
    self.rules.iter().any(|(target, lints)| {
      target.start <= warning.span.start
        && warning.span.end <= target.end
        && (lints.contains("all") || lints.contains(warning.lint))
    })
  }

  pub(crate) fn filter(&self, warnings: Vec<Warning>) -> Vec<Warning> {
    warnings
      .into_iter()
      .filter(|warning| !self.allows(warning))
      .collect()
  }

  fn lints(datum: &Datum) -> Option<BTreeSet<String>> {
    let DatumKind::Form(items) = &datum.kind else {
      return None;
    };

    let (head, rest) = items.split_first()?;

    if !head.is_keyword("allow") {
      return None;
    }

    rest
      .iter()
      .map(|item| match &item.kind {
        DatumKind::Symbol(name) => Some(name.text.clone()),
        _ => None,
      })
      .collect()
  }

  pub(crate) fn new(module: &Module) -> Self {
    Self {
      rules: module
        .discards
        .iter()
        .filter_map(|discard| {
          Some((discard.target?, Self::lints(&discard.datum)?))
        })
        .collect(),
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn allowances() {
    #[track_caller]
    fn case(source: &str, expected: &[&str]) {
      assert_eq!(
        test::warnings(source)
          .into_iter()
          .map(|warning| warning.lint)
          .collect::<Vec<&str>>(),
        expected,
        "{source}",
      );
    }

    case("#;(allow unused-variable) (fn () (let (foo 1) 2))", &[]);
    case(
      "#;(allow unused-variable) (fn () (let (foo 1) 2)) (fn () (let (foo 1) 2))",
      &["unused-variable"],
    );
    case("(fn () #;(allow unused-variable) (let (foo 1) 2))", &[]);
    case(
      "#;(allow hidden-builtin) (begin (define + 1) (fn () (let (foo 1) 2)))",
      &["unused-variable"],
    );
    case(
      "#;(allow hidden-builtin unused-variable) (begin (define + 1) (fn () (let (foo 1) 2)))",
      &[],
    );
    case(
      "#;(allow all) (begin (define + 1) (fn () (let (foo 1) 2)))",
      &[],
    );
    case(
      "#;(allow foo) (fn () (let (foo 1) 2))",
      &["unused-variable"],
    );
    case(
      "#;(foo unused-variable) (fn () (let (foo 1) 2))",
      &["unused-variable"],
    );
    case("#;allow (fn () (let (foo 1) 2))", &["unused-variable"]);
  }
}
