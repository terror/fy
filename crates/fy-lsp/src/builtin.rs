#[derive(Debug)]
pub(crate) struct Builtin {
  pub(crate) description: &'static str,
  pub(crate) name: &'static str,
  pub(crate) signature: &'static str,
}

impl Builtin {
  pub(crate) const ALL: &[Self] = &[
    Self::new("*", "(* & numbers)", "multiplies"),
    Self::new("+", "(+ & numbers)", "adds"),
    Self::new(
      "-",
      "(- number & numbers)",
      "subtracts, or negates one number",
    ),
    Self::new("/", "(/ number & numbers)", "divides, giving a float"),
    Self::new("<", "(< & values)", "whether each is less than the next"),
    Self::new("<=", "(<= & values)", "whether each is at most the next"),
    Self::new("=", "(= & values)", "whether all are equal"),
    Self::new(">", "(> & values)", "whether each is greater than the next"),
    Self::new(">=", "(>= & values)", "whether each is at least the next"),
    Self::new("Error", "(Error message)", "what `error` raises"),
    Self::new("Error?", "(Error? value)", "whether it is an `Error`"),
    Self::new("abs", "(abs n)", "size, without the sign"),
    Self::new("all?", "(all? list test)", "whether every item passes"),
    Self::new("any?", "(any? list test)", "whether some item passes"),
    Self::new("append", "(append & lists)", "joins lists together"),
    Self::new("boolean?", "(boolean? value)", "whether it is a boolean"),
    Self::new("ceiling", "(ceiling n)", "up to a whole number"),
    Self::new("characters", "(characters text)", "as a list"),
    Self::new("clear", "(clear)", "clears the screen"),
    Self::new("cons", "(cons item list)", "puts an item on the front"),
    Self::new(
      "contains?",
      "(contains? collection item)",
      "looks for an item, a key or some text",
    ),
    Self::new("div", "(div a b)", "whole division"),
    Self::new("drop", "(drop list n)", "without the first `n`"),
    Self::new("empty?", "(empty? collection)", "whether nothing is in it"),
    Self::new("ends-with?", "(ends-with? text part)", "checks the end"),
    Self::new("entries", "(entries map)", "as a list"),
    Self::new("error", "(error message)", "stops with an error"),
    Self::new("filter", "(filter list test)", "the items that pass"),
    Self::new(
      "find",
      "(find list test)",
      "the first that passes, or `nil`",
    ),
    Self::new("first", "(first list)", "the first item"),
    Self::new("float?", "(float? value)", "whether it is a float"),
    Self::new("floor", "(floor n)", "down to a whole number"),
    Self::new(
      "fold",
      "(fold list start combine)",
      "combines all items, from the left",
    ),
    Self::new("function?", "(function? value)", "whether it is a function"),
    Self::new(
      "get",
      "(get map key default)",
      "reads a key, or a position in a list",
    ),
    Self::new("integer?", "(integer? value)", "whether it is an integer"),
    Self::new("join", "(join list separator)", "text from a list"),
    Self::new("keys", "(keys map)", "as a list"),
    Self::new(
      "length",
      "(length collection)",
      "items, entries or characters",
    ),
    Self::new("list?", "(list? value)", "whether it is a list"),
    Self::new("lowercase", "(lowercase text)", "changes the case"),
    Self::new("map", "(map list change)", "changes every item"),
    Self::new("map?", "(map? value)", "whether it is a map"),
    Self::new("max", "(max & numbers)", "the largest"),
    Self::new("min", "(min & numbers)", "the smallest"),
    Self::new("mod", "(mod a b)", "what is left after whole division"),
    Self::new("nil?", "(nil? value)", "whether it is `nil`"),
    Self::new("not", "(not value)", "`true` for `false` and `nil`"),
    Self::new("number?", "(number? value)", "whether it is a number"),
    Self::new("parse-number", "(parse-number text)", "reads a number"),
    Self::new("print", "(print & values)", "writes a line"),
    Self::new("put", "(put map key value)", "a copy with a changed entry"),
    Self::new("raise", "(raise value)", "stops with a value"),
    Self::new("range", "(range start end)", "whole numbers, without `end`"),
    Self::new(
      "read-line",
      "(read-line)",
      "reads the next line of input, or `nil` when there are no more",
    ),
    Self::new("remove", "(remove map key)", "a copy without a key"),
    Self::new("replace", "(replace text from to)", "replaces every match"),
    Self::new("rest", "(rest list)", "every item but the first"),
    Self::new("reverse", "(reverse list)", "backwards"),
    Self::new("round", "(round n)", "to the nearest whole number"),
    Self::new("sleep", "(sleep seconds)", "waits"),
    Self::new(
      "slice",
      "(slice text start end)",
      "part of it, counted in characters",
    ),
    Self::new("sort", "(sort list)", "in order, keeping ties as they were"),
    Self::new(
      "sort-by",
      "(sort-by list key)",
      "in order of a key, keeping ties as they were",
    ),
    Self::new("split", "(split text separator)", "a list from text"),
    Self::new("sqrt", "(sqrt n)", "square root"),
    Self::new(
      "starts-with?",
      "(starts-with? text part)",
      "checks the start",
    ),
    Self::new("string", "(string & values)", "joins values as text"),
    Self::new("string?", "(string? value)", "whether it is a string"),
    Self::new("symbol", "(symbol text)", "makes a symbol"),
    Self::new("symbol?", "(symbol? value)", "whether it is a symbol"),
    Self::new("take", "(take list n)", "only the first `n`"),
    Self::new("trim", "(trim text)", "without space at the ends"),
    Self::new("uppercase", "(uppercase text)", "changes the case"),
    Self::new("values", "(values map)", "as a list"),
    Self::new("words", "(words text)", "as a list"),
    Self::new("zip", "(zip a b)", "pairs items up"),
  ];

  pub(crate) fn from_name(name: &str) -> Option<&'static Self> {
    Self::ALL.iter().find(|builtin| builtin.name == name)
  }

  const fn new(
    name: &'static str,
    signature: &'static str,
    description: &'static str,
  ) -> Self {
    Self {
      description,
      name,
      signature,
    }
  }
}

#[cfg(test)]
mod tests {
  use {super::*, fy_runtime::Vm};

  #[test]
  fn every_builtin_exists() {
    let mut vm = Vm::new();

    vm.scope(|scope| {
      for builtin in Builtin::ALL {
        if !matches!(builtin.name, "clear" | "sleep") {
          scope.run("foo", builtin.name).unwrap();
        }
      }
    });
  }

  #[test]
  fn highlighters_know_every_form() {
    for source in [
      include_str!("../../../editors/vscode/syntaxes/fy.tmLanguage.json"),
      include_str!("../../../www/src/lib/languages.ts"),
    ] {
      let words = source.split(['|', '(', ')', '\'']).collect::<Vec<&str>>();

      for form in fy_compiler::forms() {
        assert!(words.contains(&form), "{form}");
      }
    }
  }

  #[test]
  fn every_documented_function_is_listed() {
    let documentation = include_str!("../../../docs/reference/builtins.md");

    let names = documentation
      .lines()
      .filter_map(|line| line.strip_prefix("| ")?.split(" | ").next())
      .flat_map(|cell| cell.split('`').skip(1).step_by(2))
      .map(|code| code.trim_matches(['(', ')']))
      .filter_map(|code| code.split(' ').next());

    for name in names {
      assert!(Builtin::from_name(name).is_some(), "{name}");
    }
  }
}
