use super::*;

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
      Check::Compile.run(&generate(&input));
    }

    #[test]
    fn collecting_changes_nothing(
      input in prop::collection::vec(any::<u8>(), 0..500),
    ) {
      Check::Collect.run(&generate(&input));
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
      Check::Agree.run(&generate(&input));
    }

    #[test]
    fn lints_are_right(input in prop::collection::vec(any::<u8>(), 0..2000)) {
      Check::Lint.run(&generate(&input));
    }

    #[test]
    fn macros_preserve_programs(
      input in prop::collection::vec(any::<u8>(), 0..2000),
    ) {
      Check::Expand.run(&generate(&input));
    }

    #[test]
    fn maps_match_a_model(
      steps in prop::collection::vec(
        (0..120i64, prop::option::weighted(0.7, 0..100i64)),
        0..300,
      ),
    ) {
      let mut model = Vec::<(i64, i64)>::new();

      let mut forms = vec![
        String::from("(define (key n) (if (< n 60) (append (range 0 200) [n]) n))"),
        String::from("(define foo {})"),
      ];

      for (key, value) in steps {
        let position = model.iter().position(|(other, _)| *other == key);

        match (position, value) {
          (None, None) => {}
          (None, Some(value)) => model.push((key, value)),
          (Some(index), None) => {
            model.remove(index);
          }
          (Some(index), Some(value)) => model[index].1 = value,
        }

        forms.push(match value {
          None => format!("(set! foo (remove foo (key {key})))"),
          Some(value) => format!("(set! foo (put foo (key {key}) {value}))"),
        });
      }

      forms.push(
        "(map (entries foo) (fn ([key value]) [(if (list? key) (get key 200) key) value (= (get foo key) value)]))".into(),
      );

      let expected = model
        .iter()
        .map(|(key, value)| format!("[{key} {value} true]"))
        .collect::<Vec<String>>()
        .join(" ");

      Vm::new().scope(|scope| {
        let value = scope.run("foo", &forms.join("\n")).unwrap();

        assert_eq!(scope.display(value), format!("[{expected}]"));
      });
    }

    #[test]
    fn observing_changes_nothing(
      input in prop::collection::vec(any::<u8>(), 0..500),
    ) {
      Check::Observe.run(&generate(&input));
    }

    #[test]
    fn replays_match(input in prop::collection::vec(any::<u8>(), 0..500)) {
      Check::Replay.run(&generate(&input));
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
