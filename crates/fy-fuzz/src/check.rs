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
  const STRESSED_FUEL: u64 = Self::FUEL / 10;
  const STRESSED_MEMORY: usize = Self::MEMORY / 8;

  fn agree(source: &str) {
    let module = fy_syntax::parse("foo", source)
      .unwrap_or_else(|errors| panic!("{errors:?}"));

    let Some((expected, expected_output)) = Interpreter::run(&module.data)
    else {
      return;
    };

    let formatted = fy_syntax::format("foo", source).unwrap();

    for source in [source, &formatted] {
      let (actual, output) = Self::execute(source, Self::vm());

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
      Self::execute(source, Self::vm()),
      Self::execute(source, Self::stressed()),
    );
  }

  fn compile(source: &str) {
    let stress = source.len().is_multiple_of(2);

    let fuel = if stress {
      Self::STRESSED_FUEL
    } else {
      Self::FUEL
    };

    let mut vm = Self::vm();

    vm.fuel(Some(fuel));

    let expected = Self::execute(source, vm);

    if let (Err(Error::OutOfFuel { .. } | Error::OutOfMemory { .. }), _) =
      expected
    {
      return;
    }

    let mut vm = Vm::with_config(Config {
      nursery: 1 << (6 + source.len() % 10),
      stress,
      threshold: Some(if source.len() % 4 < 2 { 0 } else { 3 }),
    });

    vm.memory(Some(if stress {
      Self::STRESSED_MEMORY
    } else {
      Self::MEMORY
    }));

    let actual = Self::execute(source, vm);

    if let (Err(Error::OutOfMemory { .. }), _) = actual {
      return;
    }

    let text = |(result, output): (Result<String, Error>, String)| {
      (result.map_err(|error| error.to_string()), output)
    };

    assert_eq!(text(actual), text(expected));
  }

  fn execute(source: &str, vm: Vm) -> (Result<String, Error>, String) {
    Self::execute_with(source, vm, None)
  }

  fn execute_with(
    source: &str,
    mut vm: Vm,
    interrupt: Option<&Interrupt>,
  ) -> (Result<String, Error>, String) {
    let output = Output::default();

    vm.output(output.clone());

    let run = |scope: &mut Scope| {
      scope.run("foo", source).map(|value| scope.display(value))
    };

    let result = vm.scope(|scope| match interrupt {
      None => run(scope),
      Some(interrupt) => scope.interruptible(interrupt, run),
    });

    (result, output.text())
  }

  fn expand(source: &str) {
    let module = fy_syntax::parse("foo", source).unwrap();

    let rewritten = Rewriter::rewrite(source, &module.data);

    Self::same(
      Self::execute(source, Self::vm()),
      Self::execute(&rewritten, Self::vm()),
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
      Self::execute(source, Self::vm()),
      Self::execute(&Edit::apply_all(&edits, source), Self::vm()),
    );
  }

  fn observe(source: &str) {
    let mut vm = Self::stressed();

    vm.attach(Observer);

    Self::same(Self::execute(source, Self::vm()), Self::execute(source, vm));
  }

  fn replay(source: &str) {
    let interrupt = Interrupt::default();

    interrupt.trigger();

    Self::replay_with(source, None);
    Self::replay_with(source, Some(&interrupt));
  }

  fn replay_with(source: &str, interrupt: Option<&Interrupt>) {
    let entries = Rc::new(RefCell::new(Vec::new()));

    let recorded = entries.clone();

    let mut vm = Vm::new();

    vm.record(move |entry| {
      recorded.borrow_mut().push(entry);
      Ok(())
    })
    .unwrap();

    vm.fuel(Some(Self::STRESSED_FUEL));

    vm.memory(Some(Self::STRESSED_MEMORY));

    let (expected, expected_output) = Self::execute_with(source, vm, interrupt);

    let mut vm = Self::stressed();

    let output = Output::default();

    vm.output(output.clone());

    let actual = vm.scope(|scope| scope.replay(entries.take(), None));

    if let (Err(Error::OutOfMemory { .. }), _)
    | (_, Err(Error::OutOfMemory { .. })) = (&expected, &actual)
    {
      return;
    }

    assert_eq!(
      (actual.map_err(|error| error.to_string()), output.text()),
      (
        expected.map(|_| ()).map_err(|error| error.to_string()),
        expected_output
      ),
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
        Err(Error::Syntax { diagnostics, .. }) => panic!("{diagnostics:?}"),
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
    let mut vm = Vm::with_config(Config {
      stress: true,
      ..Config::default()
    });

    vm.fuel(Some(Self::STRESSED_FUEL));

    vm.memory(Some(Self::STRESSED_MEMORY));

    vm
  }

  fn vm() -> Vm {
    let mut vm = Vm::new();

    vm.fuel(Some(Self::FUEL));

    vm.memory(Some(Self::MEMORY));

    vm
  }
}
