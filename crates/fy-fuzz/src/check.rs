use super::*;

#[derive(Clone, Copy, Debug)]
pub enum Check {
  Agree,
  Collect,
  Compile,
  Expand,
  Lint,
  Observe,
  Replay,
}

impl Check {
  pub const ALL: [Self; 7] = [
    Self::Agree,
    Self::Collect,
    Self::Compile,
    Self::Expand,
    Self::Lint,
    Self::Observe,
    Self::Replay,
  ];
  const FUEL: u64 = 300_000;
  const MEMORY: usize = 1 << 20;

  fn agree(source: &str) {
    let module = fy_syntax::parse("foo", source)
      .unwrap_or_else(|errors| panic!("{errors:?}"));

    let Some((expected, expected_output)) = Interpreter::run(&module.data)
    else {
      return;
    };

    let formatted = fy_syntax::format("foo", source).unwrap();

    for source in [source, &formatted] {
      let (actual, output) = Self::evaluate(source, Vm::new());

      let actual = match actual {
        Err(Error::OutOfFuel { .. } | Error::OutOfMemory { .. }) => return,
        Err(Error::Raised { message, .. }) => Err(message),
        Err(error) => panic!("{error}"),
        Ok(value) => Ok(value),
      };

      let expected = expected
        .as_ref()
        .map(ToString::to_string)
        .map_err(Clone::clone);

      assert_eq!(
        (actual, output.as_str()),
        (expected, expected_output.as_str())
      );
    }
  }

  fn collect(source: &str) {
    Self::same(
      Self::evaluate(source, Vm::new()),
      Self::evaluate(source, Self::stressed()),
    );
  }

  fn compile(source: &str) {
    let expected = Self::evaluate(source, Vm::new());

    if let (Err(Error::OutOfFuel { .. } | Error::OutOfMemory { .. }), _) =
      expected
    {
      return;
    }

    let vm = Vm::with_config(Config {
      nursery: 1 << (6 + source.len() % 10),
      stress: source.len().is_multiple_of(2),
      threshold: Some(if source.len() % 4 < 2 { 0 } else { 3 }),
    });

    let actual = Self::execute(source, vm);

    if let (Err(Error::OutOfMemory { .. }), _) = actual {
      return;
    }

    let text = |(result, output): (Result<String, Error>, String)| {
      (result.map_err(|error| error.to_string()), output)
    };

    assert_eq!(text(actual), text(expected));
  }

  fn evaluate(source: &str, mut vm: Vm) -> (Result<String, Error>, String) {
    vm.fuel(Some(Self::FUEL));

    Self::execute(source, vm)
  }

  fn execute(source: &str, mut vm: Vm) -> (Result<String, Error>, String) {
    let output = Output::default();

    vm.memory(Some(Self::MEMORY));

    vm.output(output.clone());

    let result = vm.scope(|scope| {
      scope.run("foo", source).map(|value| scope.display(value))
    });

    (result, output.text())
  }

  fn expand(source: &str) {
    let module = fy_syntax::parse("foo", source).unwrap();

    let rewritten = Rewriter::rewrite(source, &module.data);

    Self::same(
      Self::evaluate(source, Vm::new()),
      Self::evaluate(&rewritten, Vm::new()),
    );
  }

  fn lint(source: &str) {
    let module = fy_syntax::parse("foo", source).unwrap();

    let mut vm = Vm::new();

    let analysis = fy_compiler::analyze(&module, Origin::Main, &mut vm);

    let warnings = fy_lint::run(&module, &analysis, &vm);

    let insert = |offset, text: &str| Edit {
      span: Span::new(offset, offset),
      text: text.into(),
    };

    let mut edits = warnings
      .iter()
      .flat_map(|Warning { lint, span, .. }| match *lint {
        "unreachable-code" => vec![
          insert(span.end, ")"),
          insert(span.start, "(begin (print \"unreachable\") "),
        ],
        "unused-variable" if source[span.end..].starts_with(':') => {
          let name = span.text(source);

          vec![insert(span.end + 1, &format!(" _{name}"))]
        }
        "unused-variable" => vec![insert(span.start, "_")],
        _ => Vec::new(),
      })
      .collect::<Vec<Edit>>();

    edits.sort_by_key(|edit| edit.span.start);

    Self::same(
      Self::evaluate(source, Vm::new()),
      Self::evaluate(&Edit::apply_all(&edits, source), Vm::new()),
    );
  }

  fn observe(source: &str) {
    let mut vm = Self::stressed();

    vm.attach(Observer);

    Self::same(
      Self::evaluate(source, Vm::new()),
      Self::evaluate(source, vm),
    );
  }

  fn replay(source: &str) {
    let entries = Rc::new(RefCell::new(Vec::new()));

    let recorded = entries.clone();

    let mut vm = Vm::new();

    vm.record(move |entry| {
      recorded.borrow_mut().push(entry);
      Ok(())
    })
    .unwrap();

    let (expected, expected_output) = Self::evaluate(source, vm);

    let mut vm = Self::stressed();

    let output = Output::default();

    vm.fuel(Some(Self::FUEL));

    vm.memory(Some(Self::MEMORY));

    vm.output(output.clone());

    let actual = vm.scope(|scope| scope.replay(entries.take(), None));

    Self::same(
      (expected.map(|_| String::new()), expected_output),
      (actual.map(|()| String::new()), output.text()),
    );
  }

  pub fn run(self, source: &str) {
    match self {
      Self::Agree => Self::agree(source),
      Self::Collect => Self::collect(source),
      Self::Compile => Self::compile(source),
      Self::Expand => Self::expand(source),
      Self::Lint => Self::lint(source),
      Self::Observe => Self::observe(source),
      Self::Replay => Self::replay(source),
    }
  }

  fn same(
    expected: (Result<String, Error>, String),
    actual: (Result<String, Error>, String),
  ) {
    let [expected, actual] = [expected, actual].map(|(result, output)| {
      let result = match result {
        Err(Error::OutOfFuel { .. } | Error::OutOfMemory { .. }) => {
          return None;
        }
        Err(Error::Raised { message, .. }) => Err(message),
        Err(error) => panic!("{error}"),
        Ok(value) => Ok(value),
      };

      Some((result, output))
    });

    if let (Some(expected), Some(actual)) = (expected, actual) {
      assert_eq!(actual, expected);
    }
  }

  fn stressed() -> Vm {
    Vm::with_config(Config {
      stress: true,
      ..Config::default()
    })
  }
}
