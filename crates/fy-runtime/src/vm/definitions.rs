use {super::*, pretty_assertions::assert_eq};

#[test]
fn reexpansion() {
  #[track_caller]
  fn case(sources: &[&str], expected: &str) {
    let mut vm = Vm::stress();

    vm.loader(|_| {
      Ok(
        "(macro (m a) [a]) (macro (n a) (m a)) (define (f) (m 1)) (export f m n)"
          .into(),
      )
    });

    let actual = vm.scope(|scope| {
      let (last, sources) = sources.split_last().unwrap();

      for source in sources {
        let (context, source) = match source.strip_prefix("m: ") {
          None => (Context::Main, *source),
          Some(source) => (Context::Module("m"), source),
        };

        scope.evaluate(context, "foo", source).unwrap();
      }

      match scope.run("bar", last) {
        Err(error) => error.to_string(),
        Ok(value) => scope.display(value),
      }
    });

    assert_eq!(actual, expected, "{sources:?}");
  }

  case(
    &["(macro (m) 1) (define (f) (m))", "(macro (m) 2)", "(f)"],
    "2",
  );
  case(
    &[
      "(macro (m) 1) (define (f) (m))",
      "(macro (m) 2)",
      "(macro (m) 3)",
      "(f)",
    ],
    "3",
  );
  case(
    &["(macro (m) 1) (define f (fn () (m)))", "(macro (m) 2) (f)"],
    "2",
  );
  case(
    &[
      "(macro (m) 1) (macro (n) (m)) (define (f) (n))",
      "(macro (m) 2)",
      "(f)",
    ],
    "2",
  );
  case(
    &[
      "(macro (m a) 1) (define (f) (m 5))",
      "(define (m a) a)",
      "(f)",
    ],
    "5",
  );
  case(&["(macro (m) 1) (define x (m))", "(macro (m) 2)", "x"], "1");
  case(
    &[
      "(macro (m) 1) (define (f) (m))",
      "(set! f 5)",
      "(macro (m) 2)",
      "f",
    ],
    "5",
  );
  case(
    &[
      "(macro (m) 1) (define (f) (m))",
      "(define (f) 5)",
      "(macro (m) 2)",
      "(f)",
    ],
    "5",
  );
  case(
    &["(macro (m) 1) (define (f) (m))", "(macro (m a) a)"],
    "foo:1:27: expected `(m a)`",
  );
  case(
    &[
      "(macro (m) 1) (define (f) (m))",
      "(macro (m a) a) (define (f) (m 2))",
      "(f)",
    ],
    "2",
  );
  case(
    &[
      "(import m) (define (g) [(m.f) (m.m 1) (m.n 2)])",
      "m: (macro (m a) [a a])",
      "(g)",
    ],
    "[[1 1] [1 1] [2 2]]",
  );
}

#[test]
fn failures_change_nothing() {
  let mut vm = Vm::stress();

  vm.scope(|scope| {
    scope
      .run("foo", "(macro (m) 1) (define (f) (m)) (define (g) (m))")
      .unwrap();

    scope
      .run("foo", "(macro (m a) a) (define (f) (m 1))")
      .map(|_| ())
      .unwrap_err();

    scope.run("foo", "(macro (m) 2)").unwrap();

    let value = scope.run("foo", "[(f) (g) (m)]").unwrap();

    assert_eq!(scope.display(value), "[2 2 2]");
  });
}
