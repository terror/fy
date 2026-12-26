use super::*;

pub(crate) struct QuickFix {
  pub(crate) edits: Vec<Edit>,
  pub(crate) preferred: bool,
  pub(crate) title: String,
}

impl QuickFix {
  fn allow(
    name: &str,
    problem: &Problem,
    module: &Module,
    source: &str,
  ) -> Option<Self> {
    let Span { start, .. } = Self::form(problem, module)?.span;

    let separator = if Self::is_line_start(source, start) {
      '\n'
    } else {
      ' '
    };

    Some(Self {
      edits: vec![Edit {
        span: Span::new(start, start),
        text: format!("#;(allow {name}){separator}"),
      }],
      preferred: false,
      title: format!("Allow `{name}` here"),
    })
  }

  fn form<'a>(problem: &Problem, module: &'a Module) -> Option<&'a Datum> {
    module.data.iter().find(|datum| {
      datum.span.start <= problem.span.start
        && problem.span.end <= datum.span.end
    })
  }

  fn is_line_start(source: &str, offset: usize) -> bool {
    offset == 0 || source[..offset].ends_with('\n')
  }

  pub(crate) fn new(
    problem: &Problem,
    module: &Module,
    program: &Program,
    source: &str,
    path: Option<&Path>,
    workspace: &Workspace,
  ) -> Vec<Self> {
    let ProblemKind::Lint { name, .. } = problem.kind else {
      return Vec::new();
    };

    let fix = match name {
      "unused-import" => Self::unused_import(problem, module, source),
      "unused-variable" => {
        Self::unused_variable(problem, program, source, path, workspace)
      }
      _ => None,
    };

    fix
      .into_iter()
      .chain(Self::allow(name, problem, module, source))
      .collect()
  }

  fn remove(span: Span, title: String) -> Self {
    Self {
      edits: vec![Edit {
        span,
        text: String::new(),
      }],
      preferred: true,
      title,
    }
  }

  fn unused_import(
    problem: &Problem,
    module: &Module,
    source: &str,
  ) -> Option<Self> {
    let form = Self::form(problem, module)?;

    let DatumKind::Form(items) = &form.kind else {
      return None;
    };

    let names = items.iter().find_map(|item| match &item.kind {
      DatumKind::Pair {
        key: Key::Symbol(key),
        value: Some(value),
        ..
      } if key.text == "only" => match &value.kind {
        DatumKind::List(names) if names.len() > 1 => Some(names),
        _ => None,
      },
      _ => None,
    });

    let Some(names) = names else {
      let line = source[form.span.end..]
        .split_inclusive('\n')
        .next()
        .unwrap_or_default();

      let end = if Self::is_line_start(source, form.span.start)
        && line.trim().is_empty()
      {
        form.span.end + line.len()
      } else {
        form.span.end
      };

      return Some(Self::remove(
        Span::new(form.span.start, end),
        "Remove this import".into(),
      ));
    };

    let index = names.iter().position(|name| name.span == problem.span)?;

    let (gap, span) = if index == 0 {
      let next = names[1].span.start;

      (
        Span::new(problem.span.end, next),
        Span::new(problem.span.start, next),
      )
    } else {
      let previous = names[index - 1].span.end;

      (
        Span::new(previous, problem.span.start),
        Span::new(previous, problem.span.end),
      )
    };

    Some(Self::remove(
      if gap.text(source).trim().is_empty() {
        span
      } else {
        problem.span
      },
      format!("Remove `{}`", problem.span.text(source)),
    ))
  }

  fn unused_variable(
    problem: &Problem,
    program: &Program,
    source: &str,
    path: Option<&Path>,
    workspace: &Workspace,
  ) -> Option<Self> {
    let name = format!("_{}", problem.span.text(source));

    let edits = program
      .rename(problem.span.start, &name, path, workspace)
      .ok()?;

    Some(Self {
      edits,
      preferred: true,
      title: format!("Rename to `{name}`"),
    })
  }
}

#[cfg(test)]
mod tests {
  use {super::*, pretty_assertions::assert_eq};

  #[test]
  fn fixes() {
    #[track_caller]
    fn case(source: &str, title: &str, expected: Option<&str>) {
      let workspace = Workspace::default();

      let program = |source: &str| {
        let module = Parse::new(source).module().unwrap();

        let program = Program::new(&module, source.into(), None, &workspace);

        (module, program)
      };

      let (module, before) = program(source);

      let fixed = before
        .problems()
        .flat_map(|problem| {
          QuickFix::new(problem, &module, &before, source, None, &workspace)
        })
        .find(|fix| fix.title == title)
        .map(|fix| Edit::apply_all(&fix.edits, source));

      assert_eq!(fixed.as_deref(), expected);

      if let Some(fixed) = fixed {
        let lints = |program: &Program| {
          program
            .problems()
            .filter(|problem| matches!(problem.kind, ProblemKind::Lint { .. }))
            .count()
        };

        assert_eq!(lints(&program(&fixed).1), lints(&before) - 1);
      }
    }

    case("(fn (foo) 1)", "Rename to `_foo`", Some("(fn (_foo) 1)"));
    case(
      "(fn (x) (match x {foo:} => 2))",
      "Rename to `_foo`",
      Some("(fn (x) (match x {foo: _foo} => 2))"),
    );
    case(
      "(fn () (let (_foo 1) (let (foo 2) _foo)))",
      "Rename to `_foo`",
      None,
    );
    case("(import foo)\nbar", "Remove this import", Some("bar"));
    case("(import foo) bar", "Remove this import", Some(" bar"));
    case("(import foo as: bar)", "Remove this import", Some(""));
    case("(import foo only: [bar])", "Remove this import", Some(""));
    case(
      "(import foo only: [bar baz bob])",
      "Remove `bar`",
      Some("(import foo only: [baz bob])"),
    );
    case(
      "(import foo only: [bar baz bob])",
      "Remove `baz`",
      Some("(import foo only: [bar bob])"),
    );
    case(
      "(import foo only: [bar baz bob])",
      "Remove `bob`",
      Some("(import foo only: [bar baz])"),
    );
    case(
      "(import foo only: [bar ;\nbaz bob])",
      "Remove `baz`",
      Some("(import foo only: [bar ;\n bob])"),
    );
    case(
      "1\n(fn () (fn (foo) 1))",
      "Allow `unused-variable` here",
      Some("1\n#;(allow unused-variable)\n(fn () (fn (foo) 1))"),
    );
    case(
      "1 (fn (foo) 1)",
      "Allow `unused-variable` here",
      Some("1 #;(allow unused-variable) (fn (foo) 1)"),
    );
  }
}
