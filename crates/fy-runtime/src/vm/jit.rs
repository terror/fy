use {
  super::*,
  pretty_assertions::assert_eq,
  std::panic::{self, AssertUnwindSafe},
};

#[test]
fn arithmetic() {
  let values = [
    "-1",
    "-140737488355328",
    "0",
    "0.0",
    "-0.0",
    "1",
    "1.5",
    "140737488355327",
    "140737488355328",
    "3",
    "9223372036854775807",
    "\"foo\"",
    "(sqrt -1.0)",
    "[]",
    "[1]",
    "nil",
    "true",
  ];

  let run = |source: &str, threshold| {
    let mut vm = Vm::with_config(Config {
      threshold,
      ..Config::default()
    });

    vm.scope(|scope| {
      let value = scope.run("foo", source).unwrap();

      scope.display(value)
    })
  };

  for operator in Operator::ALL {
    let name = operator.name();

    let constants = values
      .iter()
      .map(|value| format!("(foo (fn (a) ({name} a {value})))"))
      .collect::<Vec<String>>()
      .join(" ");

    let source = format!(
      "(define values [{}])
         (define (foo f)
           (let loop (values values results [])
             (match values
               [] => results
               [first & rest] =>
                 (loop rest (cons (try (f first) (catch e => e)) results)))))
         (define (bar f) (foo (fn (a) (foo (fn (b) (f a b))))))
         [(bar (fn (a b) ({name} a b)))
          (bar (fn (a b) (if ({name} a b) 1 2)))
          {constants}]",
      values.join(" "),
    );

    assert_eq!(run(&source, Some(0)), run(&source, None));
  }
}

#[test]
fn callbacks_compile() {
  let mut vm = Vm::new();

  vm.raw_function("foo", |scope, arguments| scope.call(arguments[0], &[]))
    .unwrap();

  vm.scope(|scope| {
    let value = scope
      .run("foo", "(define (bar) (foo (fn () 1))) (bar)")
      .unwrap();

    assert_eq!(scope.extract::<i64>(value).unwrap(), 1);
  });
}

#[test]
fn large_functions_are_interpreted() {
  #[track_caller]
  fn case(count: usize, expected: bool) {
    let mut vm = Vm::new();

    let body = "(set! b (+ b (first [(bar a)]))) ".repeat(count);

    let source = format!(
      "(define (bar a) (+ a 1)) (define (foo a) (define b 0) {body} b) (foo 1)"
    );

    let value = vm.scope(|scope| {
      let value = scope.run("foo", &source).unwrap();

      scope.extract::<usize>(value).unwrap()
    });

    assert_eq!(value, 2 * count);

    let foo = vm
      .store
      .prototypes
      .position(|prototype| prototype.name == "foo")
      .unwrap();

    assert_eq!(vm.tier.jit().is_compiled(foo), expected);
  }

  case(1, true);
  case(50, true);
  case(500, false);
}

#[test]
fn panics_unwind() {
  let mut vm = Vm::new();

  vm.define("foo", Value::object(0)).unwrap();

  let payload = panic::catch_unwind(AssertUnwindSafe(|| {
    vm.scope(|scope| scope.run("foo", "(length foo)").map(|_| ()))
  }))
  .unwrap_err();

  assert_eq!(payload.downcast_ref::<String>().unwrap(), "stale value");
}
