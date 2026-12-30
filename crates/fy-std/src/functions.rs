use super::*;

pub fn all(arguments: Vec<String>) -> Vec<Package> {
  contained()
    .into_iter()
    .chain([files(), process(arguments), time()])
    .collect()
}

pub fn contained() -> Vec<Package> {
  vec![
    array(),
    json(),
    math(),
    path(),
    random(),
    regex(),
    set(),
    test().raw_function("add-test", |scope, _| scope.value(())),
    text(),
  ]
}

#[cfg(test)]
mod tests {
  use {
    super::*, fy_runtime::Vm, pretty_assertions::assert_eq, tempfile::TempDir,
  };

  #[track_caller]
  fn case(module: &str, source: &str, expected: &str) {
    let mut vm = Vm::new();

    for package in all(vec!["foo".into(), "bar".into()]) {
      vm.package(package);
    }

    let source = format!("(import fy/{module}) {source}");

    let actual = vm.scope(|scope| match scope.run("foo", &source) {
      Err(Error::Raised { message, .. }) => message,
      Err(error) => error.to_string(),
      Ok(value) => scope.display(value),
    });

    assert_eq!(actual, expected, "{source}");
  }

  #[test]
  fn arrays() {
    #[track_caller]
    fn case(source: &str, expected: &str) {
      super::tests::case(
        "array",
        &format!("(define foo (array.from [1 2 3])) {source}"),
        expected,
      );
    }

    case(
      "[(array.at foo 0) (array.at foo 2) (array.last foo)]",
      "[1 3 3]",
    );
    case("(array.at foo 3)", "position 3 is outside of 3 items");
    case("(array.at foo -1)", "position -1 is outside of 3 items");
    case("(array.length (array.push foo 4))", "4");
    case("(array.to-list (array.push (array.pop foo) 4))", "[1 2 4]");
    case(
      "(array.pop array.empty)",
      "position -1 is outside of 0 items",
    );
    case("(array.to-list (array.replace foo 1 0))", "[1 0 3]");
    case("(array.to-list (array.slice foo 1 3))", "[2 3]");
    case("(array.to-list (array.update foo 0 -))", "[-1 2 3]");
    case("(= (array.push (array.pop foo) 3) foo)", "true");
  }

  #[test]
  fn file_system() {
    #[track_caller]
    fn case(foo: &str, source: &str, expected: &str) {
      super::tests::case(
        "files",
        &format!("(define foo \"{foo}\") {source}"),
        expected,
      );
    }

    let tempdir = TempDir::new().unwrap();

    let foo = tempdir.path().join("foo");

    let foo = foo.to_str().unwrap().replace('\\', "/");

    case(
      &foo,
      "[(files.exists? foo) (files.folder? foo)]",
      "[false false]",
    );
    case(&foo, "(files.make-folder \"{foo}/a/b\")", "nil");
    case(
      &foo,
      "[(files.exists? foo) (files.folder? foo)]",
      "[true true]",
    );
    case(&foo, "(files.write \"{foo}/c\" \"bar\")", "nil");
    case(&foo, "(files.append \"{foo}/c\" \"baz\")", "nil");
    case(&foo, "(files.read \"{foo}/c\")", "\"barbaz\"");
    case(&foo, "(files.copy \"{foo}/c\" \"{foo}/d\")", "nil");
    case(&foo, "(files.rename \"{foo}/c\" \"{foo}/e\")", "nil");
    case(&foo, "(files.remove \"{foo}/a/b\")", "nil");
    case(&foo, "(files.list foo)", "[\"a\" \"d\" \"e\"]");
    case(&foo, "(files.remove \"{foo}/d\")", "nil");
    case(&foo, "(files.list foo)", "[\"a\" \"e\"]");

    let error = fs::read_to_string(format!("{foo}/c")).unwrap_err();

    case(
      &foo,
      "(files.read \"{foo}/c\")",
      &format!("`{foo}/c` can't be read: {error}"),
    );
  }

  #[test]
  fn json() {
    #[track_caller]
    fn case(source: &str, expected: &str) {
      super::tests::case("json", source, expected);
    }

    case(
      r##"(json.parse r#"{"b": [1, 2.5, -3], "a": {"c": null, "d": true}}"#)"##,
      "{b: [1 2.5 -3] a: {c: nil d: true}}",
    );
    case(r#"(json.parse "\"\\u00e9\"")"#, "\"é\"");
    case(
      "(json.parse \"18446744073709551615\")",
      "1.8446744073709552e19",
    );
    case(
      "(json.parse \"[1\")",
      "EOF while parsing a list at line 1 column 2",
    );
    case(
      "(= (json.write {b: [1 2.5 nil] a: \"c\"}) r#\"{\"b\":[1,2.5,null],\"a\":\"c\"}\"#)",
      "true",
    );
    case("(json.write [1] indent: 2)", r#""[\n  1\n]""#);
    case("(json.write (sqrt -1))", "JSON has no number for +nan");
    case(
      "(json.write {1: 2})",
      "JSON keys are strings, found integer",
    );
    case("(json.write print)", "JSON has no way to write a function");
    case(
      "(json.write (fold (range 0 200) [] (fn (a _) [a])))",
      "the value is nested too deeply for JSON",
    );
  }

  #[test]
  fn math() {
    #[track_caller]
    fn case(source: &str, expected: &str) {
      super::tests::case("math", source, expected);
    }

    case("[(math.sin 0) (math.cos 0) (math.tan 0)]", "[0.0 1.0 0.0]");
    case(
      "[(math.asin 0) (math.acos 1) (math.atan 0)]",
      "[0.0 0.0 0.0]",
    );
    case("(= (math.atan2 1 0) (/ math.pi 2))", "true");
    case(
      "[(math.exp 0) (math.log 1) (math.log 8 base: 2)]",
      "[1.0 0.0 3.0]",
    );
    case(
      "[(math.power 3 13) (math.power 2 62) (math.power 5 0)]",
      "[1594323 4611686018427387904 1]",
    );
    case("[(math.power 2 -1) (math.power 4 0.5)]", "[0.5 2.0]");
    case("(math.power 2 63)", "integer overflow");
    case("(map [-1 5 11] (fn (n) (math.clamp n 0 10)))", "[0 5 10]");
    case("(map [-3 0 0.5] math.sign)", "[-1 0 1]");
    case("(math.sum [1 2 3])", "6");
  }

  #[test]
  fn paths() {
    #[track_caller]
    fn case(source: &str, expected: &str) {
      super::tests::case("path", source, expected);
    }

    case(
      "(= (path.join \"foo\" \"bar\" \"baz\") (path.join (path.join \"foo\" \"bar\") \"baz\"))",
      "true",
    );
    case(
      "(define foo \"foo/bar.baz\") [(path.folder foo) (path.name foo) (path.stem foo) (path.extension foo)]",
      r#"["foo" "bar.baz" "bar" "baz"]"#,
    );
    case(
      "[(path.folder \"/\") (path.name \"/\") (path.extension \"foo\")]",
      "[nil nil nil]",
    );
  }

  #[test]
  fn processes() {
    #[track_caller]
    fn case(source: &str, expected: &str) {
      super::tests::case("process", source, expected);
    }

    case("process.arguments", r#"["foo" "bar"]"#);
    case("(process.variable \"FY_FOO\")", "nil");
    case("(string? (process.variable \"PATH\"))", "true");

    if cfg!(unix) {
      case(
        "(process.run \"sh\" \"-c\" \"cat; pwd; echo bar >&2; exit 3\" input: \"foo \" folder: \"/\")",
        r#"{status: 3 output: "foo /\n" error: "bar\n"}"#,
      );
      case(
        r#"
          (define foo
            (process.start "sh" "-c" "cat; echo é >&2; pwd; exit 3"
              input: "bar "
              folder: "/"))
          (define output "")
          (while (process.running? foo)
            (set! output (string output (process.read foo))))
          [output (process.status foo) (process.read foo)]
        "#,
        r#"["bar é\n/\n" 3 ""]"#,
      );
      case(
        r#"
          (define foo (process.start "sh" "-c" "sleep 60; :"))
          (define before [(process.running? foo) (process.status foo)])
          (process.stop foo)
          (while (process.running? foo))
          [before (process.status foo)]
        "#,
        "[[true nil] nil]",
      );
      case(
        r#"
          (define foo (process.start "printf" "a\\377"))
          (while (process.running? foo))
        "#,
        "the command wrote something that isn't text",
      );
      case(
        "(process.start \"/foo\")",
        "`/foo` can't be run: No such file or directory (os error 2)",
      );
    }
  }

  #[test]
  fn random() {
    #[track_caller]
    fn case(source: &str, expected: &str) {
      super::tests::case("random", source, expected);
    }

    case(
      "(define (roll) (random.seed 1) (map (range 0 5) (fn (_) (random.integer 0 100)))) (= (roll) (roll))",
      "true",
    );
    case(
      "(all? (range 0 100) (fn (_) (contains? [2 3] (random.integer 2 4))))",
      "true",
    );
    case(
      "(all? (range 0 100) (fn (_) (<= 0 (random.float) 0.9999999999999999)))",
      "true",
    );
    case("(sort (random.shuffle [1 2 3]))", "[1 2 3]");
    case("(random.pick [1])", "1");
    case("(random.pick [])", "there is nothing to choose from");
  }

  #[test]
  fn regex() {
    #[track_caller]
    fn case(source: &str, expected: &str) {
      super::tests::case("regex", source, expected);
    }

    case(
      "[(regex.find \"foo12\" \"[0-9]+\") (regex.find \"foo\" \"[0-9]\")]",
      r#"["12" nil]"#,
    );
    case("(regex.find-all \"a1b22\" \"[0-9]+\")", r#"["1" "22"]"#);
    case(
      "(regex.groups \"foo=bar\" \"(\\\\w+)=(\\\\w+)(;)?\")",
      r#"["foo=bar" "foo" "bar" nil]"#,
    );
    case("(regex.matches? \"foo\" \"^o\")", "false");
    case("(regex.positions \"éa é\" \"é\")", "[[0 1] [3 4]]");
    case(
      "(regex.replace \"foo bar\" \"(o+)\" \"<$1>\")",
      "\"f<oo> bar\"",
    );
    case("(regex.split \"a, b,c\" \", *\")", r#"["a" "b" "c"]"#);
  }

  #[test]
  fn sets() {
    #[track_caller]
    fn case(source: &str, expected: &str) {
      super::tests::case(
        "set",
        &format!(
          "(define a (set.from [1 2 2])) (define b (set.from [2 3])) {source}"
        ),
        expected,
      );
    }

    case("(keys (set.add a 5 1))", "[1 2 5]");
    case("(keys (set.union a b))", "[1 2 3]");
    case("(keys (set.intersection a b))", "[2]");
    case("(keys (set.difference a b))", "[1]");
    case(
      "[(set.subset? a b) (set.subset? (set.from [2]) b)]",
      "[false true]",
    );
  }

  #[test]
  fn tests() {
    let tests = Tests::default();

    let mut vm = Vm::new();

    vm.package(tests.package());

    vm.loader(|_| {
      Ok("(import fy/test) (test.test \"foo\" nil) (export)".into())
    });

    let source = "
      (import bar as: _bar)
      (import fy/test only: [check check-error test])
      (test \"a\" (check 1 1.0) (check true))
      (test \"b\" (check (+ 1 1) \"3\"))
      (test \"c\" (check nil))
      (test \"d\" (check-error (error \"foo\") \"foo\"))
      (test \"e\" (check-error 1 \"foo\"))";

    let mut results = Vec::new();

    vm.scope(|scope| {
      scope.run("foo", source).unwrap();

      tests.run(scope, "foo", |name, result| {
        results
          .push((name.to_string(), result.map_err(|error| error.to_string())));
      });
    });

    assert_eq!(
      results,
      [
        ("a".into(), Ok(())),
        ("b".into(), Err("foo:5:17: expected \"3\", found 2".into())),
        ("c".into(), Err("foo:6:17: the check failed".into())),
        ("d".into(), Ok(())),
        (
          "e".into(),
          Err("foo:8:17: expected \"foo\", found nil".into())
        ),
      ]
    );
  }

  #[test]
  fn texts() {
    #[track_caller]
    fn case(source: &str, expected: &str) {
      super::tests::case("text", source, expected);
    }

    case(
      "(map [\"\" \"foo\" \"é\"] text.capitalize)",
      r#"["" "Foo" "É"]"#,
    );
    case(
      "[(text.pad-left \"a\" 3) (text.pad-right \"a\" 3 fill: \".\") (text.center \"a\" 4)]",
      r#"["  a" "a.." " a  "]"#,
    );
    case("(text.pad-left \"foo\" 1)", "\"foo\"");
    case(
      "[(text.fixed 1.005 1) (text.fixed 2 3)]",
      r#"["1.0" "2.000"]"#,
    );
    case("(text.indent \"a\\nb\" \"> \")", r#""> a\n> b""#);
    case(
      "[(text.index \"éa\" \"a\") (text.index \"a\" \"b\")]",
      "[1 nil]",
    );
    case("(text.lines \"a\\n\\nb\\n\")", r#"["a" "" "b"]"#);
    case(
      "[(text.trim-left \" a \") (text.trim-right \" a \")]",
      r#"["a " " a"]"#,
    );
  }

  #[test]
  fn time() {
    #[track_caller]
    fn case(source: &str, expected: &str) {
      super::tests::case("time", source, expected);
    }

    case(
      "(map [0 951782400 951868799.5 1782864000 -1] time.format)",
      r#"["1970-01-01T00:00:00Z" "2000-02-29T00:00:00Z" "2000-02-29T23:59:59Z" "2026-07-01T00:00:00Z" "1969-12-31T23:59:59Z"]"#,
    );
    case(
      "(map [0 1782864000] (fn (n) (time.date n).weekday))",
      r#"["Thursday" "Wednesday"]"#,
    );
    case(
      "(define start (time.now)) (time.sleep 0.01) (>= (- (time.now) start) 0.005)",
      "true",
    );
  }
}
