use super::*;

const FUEL: u64 = 10_000_000;

pub fn agree(input: &[u8]) {
  let source = generate(input);

  let module = fy_syntax::parse("foo", &source)
    .unwrap_or_else(|errors| panic!("{errors:?}\n{source}"));

  let Some((expected, expected_output)) = Interpreter::run(&module.data) else {
    return;
  };

  let formatted = fy_syntax::format("foo", &source).unwrap();

  for source in [&source, &formatted] {
    let (actual, output) = evaluate(source, Vm::new());

    let actual = match actual {
      Err(Error::OutOfFuel { .. }) => return,
      Err(Error::Raised { message, .. }) => Err(message),
      Err(error) => panic!("{error}\n{source}"),
      Ok(value) => Ok(value),
    };

    let expected = expected
      .as_ref()
      .map(ToString::to_string)
      .map_err(Clone::clone);

    assert_eq!(
      (actual, output.as_str()),
      (expected, expected_output.as_str()),
      "\n{source}"
    );
  }
}

pub fn compile(input: &[u8]) {
  let source = generate(input);

  let expected = evaluate(&source, Vm::new());

  if let (Err(Error::OutOfFuel { .. }), _) = expected {
    return;
  }

  let text = |(result, output): (Result<String, Error>, String)| {
    (result.map_err(|error| error.to_string()), output)
  };

  let expected = text(expected);

  let vm = Vm::with_config(Config {
    stress: input.len().is_multiple_of(2),
    threshold: Some(if input.len() % 4 < 2 { 0 } else { 3 }),
  });

  assert_eq!(text(execute(&source, vm)), expected, "\n{source}");
}

pub fn edit(source: &str, start: usize, end: usize, text: &str) {
  let start = source.floor_char_boundary(start);

  let end = source.floor_char_boundary(end).max(start);

  let edit = Edit {
    span: Span::new(start, end),
    text: text.into(),
  };

  assert_eq!(
    Parse::new(source).edit(&edit),
    Parse::new(&edit.apply(source))
  );
}

fn evaluate(source: &str, mut vm: Vm) -> (Result<String, Error>, String) {
  vm.fuel(Some(FUEL));

  execute(source, vm)
}

fn execute(source: &str, mut vm: Vm) -> (Result<String, Error>, String) {
  let output = Output::default();

  vm.output(output.clone());

  let result = vm
    .scope(|scope| scope.run("foo", source).map(|value| scope.display(value)));

  (result, output.text())
}

pub fn collect(input: &[u8]) {
  let source = generate(input);

  same(
    evaluate(&source, Vm::new()),
    evaluate(
      &source,
      Vm::with_config(Config {
        stress: true,
        ..Config::default()
      }),
    ),
    &source,
  );
}

pub fn expand(input: &[u8]) {
  let source = generate(input);

  let rewritten =
    Rewriter::rewrite(&source, &fy_syntax::parse("foo", &source).unwrap().data);

  same(
    evaluate(&source, Vm::new()),
    evaluate(&rewritten, Vm::new()),
    &rewritten,
  );
}

pub fn format(source: &str) {
  let Ok(formatted) = fy_syntax::format("foo", source) else {
    return;
  };

  assert_eq!(
    fy_syntax::format("foo", &formatted).as_deref(),
    Ok(formatted.as_str()),
    "{source}"
  );

  let shape = |source: &str| {
    fy_syntax::parse("foo", source)
      .unwrap()
      .data
      .iter()
      .map(strip)
      .collect::<Vec<String>>()
  };

  assert_eq!(shape(source), shape(&formatted), "{source}");
}

pub fn generate(input: &[u8]) -> String {
  Generator::new(&mut Unstructured::new(input)).program()
}

pub fn observe(input: &[u8]) {
  let source = generate(input);

  let mut vm = Vm::with_config(Config {
    stress: true,
    ..Config::default()
  });

  vm.attach(Observer);

  same(evaluate(&source, Vm::new()), evaluate(&source, vm), &source);
}

pub fn replay(input: &[u8]) {
  let source = generate(input);

  let entries = Rc::new(RefCell::new(Vec::new()));

  let recorded = entries.clone();

  let mut vm = Vm::new();

  vm.record(move |entry| {
    recorded.borrow_mut().push(entry);
    Ok(())
  })
  .unwrap();

  let (expected, expected_output) = evaluate(&source, vm);

  let mut vm = Vm::with_config(Config {
    stress: true,
    ..Config::default()
  });

  let output = Output::default();

  vm.fuel(Some(FUEL));

  vm.output(output.clone());

  let actual = vm.scope(|scope| scope.replay(entries.take(), None));

  same(
    (expected.map(|_| String::new()), expected_output),
    (actual.map(|()| String::new()), output.text()),
    &source,
  );
}

pub fn run(source: &str) {
  let mut vm = Vm::new();

  vm.output(io::sink());

  vm.fuel(Some(10_000));

  vm.memory(Some(1 << 20));

  vm.scope(|scope| {
    if let Ok(value) = scope.run("foo", source) {
      scope.display(value);
    }
  });
}

fn same(
  expected: (Result<String, Error>, String),
  actual: (Result<String, Error>, String),
  source: &str,
) {
  let [expected, actual] = [expected, actual].map(|(result, output)| {
    let result = match result {
      Err(Error::OutOfFuel { .. }) => return None,
      Err(Error::Raised { message, .. }) => Err(message),
      Err(error) => panic!("{error}\n{source}"),
      Ok(value) => Ok(value),
    };

    Some((result, output))
  });

  if let (Some(expected), Some(actual)) = (expected, actual) {
    assert_eq!(actual, expected, "\n{source}");
  }
}

fn strip(datum: &Datum) -> String {
  let mut text = format!("{datum:?}");

  while let Some(start) = text.find("Span {") {
    let end = start + text[start..].find('}').unwrap();
    text.replace_range(start..=end, "_");
  }

  text
}

pub fn syntax(source: &str) {
  assert_eq!(Parse::new(source).root().text(), source);
}

#[cfg(test)]
mod tests {
  use {super::*, proptest::prelude::*};

  fn source() -> impl Strategy<Value = String> {
    let token = prop_oneof![
      prop::sample::select(vec![
        "(", ")", "[", "]", "{", "}", "\"", "\"\"\"", ";", "#;", "'", "`", ",",
        ",@", ":", "a:", ".", ".b", "&", "=>", "...", " ", "\n", "\r\n", "\\",
        "\\{", "r\"", "a", "b.c", "define", "let", "fn", "if", "macro",
        "match", "try", "catch", "nil", "true", "1", "-2.5", "1e9", "+nan",
        "_", "ō", "\t",
      ])
      .prop_map(String::from),
      any::<char>().prop_map(String::from),
    ];

    prop::collection::vec(token, 0..40).prop_map(|tokens| tokens.concat())
  }

  proptest! {
    #![proptest_config(ProptestConfig {
      failure_persistence: None,
      ..ProptestConfig::default()
    })]

    #[test]
    fn compiling_changes_nothing(
      input in prop::collection::vec(any::<u8>(), 0..1000),
    ) {
      compile(&input);
    }

    #[test]
    fn collecting_changes_nothing(
      input in prop::collection::vec(any::<u8>(), 0..500),
    ) {
      collect(&input);
    }

    #[test]
    fn edits_match_full_parses(
      source in source(),
      start in 0..80usize,
      length in 0..8usize,
      text in source(),
    ) {
      edit(&source, start, start + length, &text);
    }

    #[test]
    fn formatting_is_stable(source in source()) {
      format(&source);
    }

    #[test]
    fn interpreters_agree(input in prop::collection::vec(any::<u8>(), 0..2000)) {
      agree(&input);
    }

    #[test]
    fn macros_preserve_programs(
      input in prop::collection::vec(any::<u8>(), 0..2000),
    ) {
      expand(&input);
    }

    #[test]
    fn observing_changes_nothing(
      input in prop::collection::vec(any::<u8>(), 0..500),
    ) {
      observe(&input);
    }

    #[test]
    fn replays_match(input in prop::collection::vec(any::<u8>(), 0..500)) {
      replay(&input);
    }

    #[test]
    fn programs_format(input in prop::collection::vec(any::<u8>(), 0..1000)) {
      format(&generate(&input));
    }

    #[test]
    fn running_never_panics(source in source()) {
      run(&source);
    }

    #[test]
    fn syntax_is_lossless(source in source()) {
      syntax(&source);
    }
  }
}
