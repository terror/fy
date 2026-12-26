use super::*;

#[track_caller]
pub(crate) fn case(lint: &str, source: &str, expected: &[(&str, &str)]) {
  let warnings = warnings(source)
    .into_iter()
    .filter(|warning| warning.lint == lint)
    .map(|warning| (warning.span.text(source), warning.message))
    .collect::<Vec<(&str, String)>>();

  let expected = expected
    .iter()
    .map(|(text, message)| (*text, message.to_string()))
    .collect::<Vec<(&str, String)>>();

  assert_eq!(warnings, expected, "{source}");
}

pub(crate) fn warnings(source: &str) -> Vec<Warning> {
  let module = fy_syntax::parse("foo", source).unwrap();

  let mut environment = Vm::new();

  let analysis = analyze(&module, Origin::Main, &mut environment);

  run(&module, &analysis, &environment)
}
