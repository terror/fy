use super::*;

pub(crate) fn alternative_names(
  items: &[Datum],
  span: Span,
  names: &mut Names,
) -> Result {
  let alternatives = items
    .iter()
    .map(|item| {
      let mut names = Names::new();
      pattern_names(item, &mut names)?;
      names.sort_by(|(a, _), (b, _)| a.cmp(b));
      Ok(names)
    })
    .collect::<Result<Vec<Names>>>()?;

  let Some((first, rest)) = alternatives.split_first() else {
    return Ok(());
  };

  let same = |other: &Names| {
    first
      .iter()
      .map(|(name, _)| name)
      .eq(other.iter().map(|(name, _)| name))
  };

  if !rest.iter().all(same) {
    return Err(CompileError::new(CompileErrorKind::OrNames, span));
  }

  names.extend(first.iter().cloned());

  Ok(())
}

pub fn analyze<E: Environment>(
  module: &Module,
  origin: Origin,
  environment: &mut E,
) -> Analysis<E::Error> {
  let (lambda, mut analysis) =
    ModuleLowerer::new(environment, Namespace::default(), origin, true)
      .lower(module, &[]);

  if analysis.errors.iter().all(|error| {
    matches!(
      &error.kind,
      CompileErrorKind::Undefined { name, .. } if !is_capitalized(name)
    )
  }) {
    let is_builtin = |name: &str| environment.is_builtin(name);

    let context = LintContext::new(&lambda.body, &analysis.index, &is_builtin);

    analysis.warnings = Analyzer::run(&context);
  }

  analysis
}

pub(crate) fn claim(
  declared: &mut BTreeSet<Name>,
  name: &Name,
  span: Span,
) -> Result {
  if declared.insert(name.clone()) {
    Ok(())
  } else {
    Err(CompileError::new(
      CompileErrorKind::Duplicate {
        name: name.to_string(),
      },
      span,
    ))
  }
}

pub fn compile<E: Environment>(
  script: &Rc<Script>,
  module: &Module,
  namespace: Namespace,
  locals: &[String],
  environment: &mut E,
) -> Result<Program, Failure<E::Error>> {
  let (
    lambda,
    Analysis {
      defined,
      definitions,
      errors,
      failures,
      namespace,
      ..
    },
  ) = ModuleLowerer::new(environment, namespace, script.origin.clone(), false)
    .lower(module, locals);

  if let Some((span, failure)) = failures.into_iter().next() {
    return Err(Failure::Import(span, failure));
  }

  if !errors.is_empty() {
    return Err(Failure::Compile(errors));
  }

  Ok(Program {
    defined,
    definitions,
    namespace,
    prototype: Generator::generate(environment, lambda, script),
  })
}

pub(crate) fn distinct_keys(data: &[Datum]) -> Result {
  let mut keys = BTreeSet::new();

  for datum in data {
    if let DatumKind::Pair { key, label, .. } = &datum.kind
      && !keys.insert(key.normalize())
    {
      return Err(CompileError::new(CompileErrorKind::DuplicateKey, *label));
    }
  }

  Ok(())
}

pub fn forms() -> impl Iterator<Item = &'static str> {
  CoreForm::ALL.iter().map(|form| form.name())
}

pub(crate) fn grow<T>(f: impl FnOnce() -> T) -> T {
  const NEEDED: usize = 1 << 19;
  const SIZE: usize = 1 << 22;

  stacker::maybe_grow(NEEDED, SIZE, f)
}

pub fn heights<E: Environment>(
  environment: &E,
  prototype: &Prototype,
) -> Result<BTreeMap<Address, usize>, VerifyError> {
  Verifier::heights(environment, prototype)
}

pub(crate) fn is_capitalized(name: &str) -> bool {
  name.starts_with(|c: char| c.is_ascii_uppercase())
}

pub(crate) fn is_function(target: &Datum) -> bool {
  matches!(
    &target.kind,
    DatumKind::Form(items) if matches!(
      items.first(),
      Some(Datum { kind: DatumKind::Symbol(name), .. })
        if !is_capitalized(&name.text)
    )
  )
}

pub fn lints() -> impl Iterator<Item = &'static str> {
  Analyzer::LINTS.iter().map(|lint| lint.name())
}

pub(crate) fn pattern_names(datum: &Datum, names: &mut Names) -> Result {
  match &datum.kind {
    DatumKind::Form(items) => {
      let Some((head, items)) = items.split_first() else {
        return Ok(());
      };

      if head.is_keyword("or") {
        alternative_names(items, datum.span, names)
      } else if head.is_keyword("when") {
        items
          .first()
          .map_or(Ok(()), |pattern| pattern_names(pattern, names))
      } else {
        items.iter().try_for_each(|item| pattern_names(item, names))
      }
    }
    DatumKind::List(items) | DatumKind::Map(items) => {
      items.iter().try_for_each(|item| pattern_names(item, names))
    }
    DatumKind::Pair { key, label, value } => match (key, value) {
      (_, Some(value)) => pattern_names(value, names),
      (Key::Symbol(name), None) => {
        names.push((name.clone(), *label));
        Ok(())
      }
      _ => Ok(()),
    },
    DatumKind::Spread(datum) => pattern_names(datum, names),
    DatumKind::Symbol(name) => {
      if name == "else" {
        return Err(CompileError::new(
          CompileErrorKind::Reserved {
            word: name.to_string(),
          },
          datum.span,
        ));
      }

      if name != "_" && !is_capitalized(&name.text) {
        names.push((name.clone(), datum.span));
      }

      Ok(())
    }
    _ => Ok(()),
  }
}

pub(crate) fn target_names(target: &Datum) -> Result<Names> {
  if let DatumKind::Form(items) = &target.kind
    && is_function(target)
  {
    let mut names = Names::new();

    pattern_names(&items[0], &mut names)?;

    if names.is_empty() {
      return Err(CompileError::new(
        CompileErrorKind::Reserved { word: "_".into() },
        items[0].span,
      ));
    }

    return Ok(names);
  }

  if let DatumKind::Symbol(name) = &target.kind
    && is_capitalized(&name.text)
  {
    return Err(CompileError::new(
      CompileErrorKind::Capitalized,
      target.span,
    ));
  }

  let mut names = Names::new();

  pattern_names(target, &mut names)?;

  if matches!(target.kind, DatumKind::Symbol(_)) && names.is_empty() {
    return Err(CompileError::new(
      CompileErrorKind::Reserved { word: "_".into() },
      target.span,
    ));
  }

  Ok(names)
}

pub fn usage(name: &str) -> Option<&'static str> {
  CoreForm::from_name(name).map(CoreForm::usage)
}

#[cfg(test)]
mod tests {
  use {super::*, std::thread};

  #[test]
  fn nesting() {
    #[track_caller]
    fn case(open: &str, close: &str) {
      let source = format!("{}1{}", open.repeat(100), close.repeat(100));

      thread::Builder::new()
        .stack_size(1 << 20)
        .spawn(move || {
          let module = fy_syntax::parse("foo", &source).unwrap();

          let script = Rc::new(Script {
            name: "foo".into(),
            origin: Origin::Main,
            text: source.into(),
          });

          compile(
            &script,
            &module,
            Namespace::default(),
            &[],
            &mut TestEnvironment::default(),
          )
          .unwrap();
        })
        .unwrap()
        .join()
        .unwrap();
    }

    case("(let loop (a 1) ", ")");
    case("(match 1 [a] => ", ")");
    case("{a: ", "}");
  }

  #[test]
  fn errors() {
    #[track_caller]
    fn case(source: &str, text: &str, message: &str) {
      let module = fy_syntax::parse("foo", source).unwrap();

      let script = Rc::new(Script {
        name: "foo".into(),
        origin: Origin::Main,
        text: source.into(),
      });

      let Err(Failure::Compile(errors)) = compile(
        &script,
        &module,
        Namespace::default(),
        &[],
        &mut TestEnvironment::default(),
      ) else {
        panic!("{source} compiled");
      };

      assert_eq!(
        errors
          .iter()
          .map(|error| (error.span.text(source), error.kind.to_string()))
          .collect::<Vec<(&str, String)>>(),
        [(text, message.replace('~', "`"))]
      );
    }

    case("(+ x 1)", "x", "~x~ is not defined");
    case(
      "(let (foobar 1) foobra)",
      "foobra",
      "~foobra~ is not defined, did you mean ~foobar~?",
    );
    case(
      "(struct Foo barbar) (fn ((Foo barbra: 1)) 1)",
      "barbra:",
      "~Foo~ has no field ~barbra~, did you mean ~barbar~?",
    );
    case(
      "app",
      "app",
      "~app~ is lent by the host, import it with ~(import host/app)~",
    );
    case("(if 1 2)", "(if 1 2)", "expected ~(if test then else)~");
    case("if", "if", "expected ~(if test then else)~");
    case(
      "(cond 1 => 2)",
      "1 => 2",
      "expected ~(cond test => result ... else => result)~",
    );
    case(
      "(let (x) 1)",
      "x",
      "expected ~(let (name value ...) body ...)~",
    );
    case("(define x 1) (define x 2)", "x", "~x~ is already defined");
    case("(fn (x [x]) 1)", "x", "~x~ is already defined");
    case(
      "(define Foo 1)",
      "Foo",
      "only structs can have capitalized names",
    );
    case("(struct foo)", "foo", "struct names must be capitalized");
    case("(struct Foo a a)", "a", "~a~ is already defined");
    case(
      "(struct Foo Bar)",
      "Bar",
      "only structs can have capitalized names",
    );
    case("(struct Foo _)", "_", "~_~ can't be used as a name");
    case(
      "(struct Foo a) (fn ((Foo a b)) 1)",
      "(Foo a b)",
      "~Foo~ has 1 field, found 2",
    );
    case(
      "(struct Foo a) (fn ((Foo b: 1)) 1)",
      "b:",
      "~Foo~ has no field ~b~",
    );
    case(
      "(struct Foo a) (fn (Foo) 1)",
      "Foo",
      "match its fields with ~(Foo ...)~",
    );
    case(
      "(fn () (struct Foo))",
      "(struct Foo)",
      "~struct~ can only be used at the top of a file",
    );
    case(
      "(+ 1 (define x 1))",
      "(define x 1)",
      "~define~ can only be used at the top of a file or body",
    );
    case(
      "(struct Foo a) (struct Foo a b)",
      "Foo",
      "~Foo~ is already defined",
    );
    case(
      "(macro (f))",
      "(macro (f))",
      "expected ~(macro (name pattern ...) body ...)~",
    );
    case(
      "(macro (F) 1)",
      "F",
      "only structs can have capitalized names",
    );
    case("(macro (else) 1)", "else", "~else~ can't be used as a name");
    case(
      "(macro f (g) => 1)",
      "(g) => 1",
      "expected ~(macro (name pattern ...) body ...)~",
    );
    case(
      "(macro (f) 1) (define (f) 1)",
      "f",
      "~f~ is already defined",
    );
    case("(macro (f a a) 1)", "a", "~a~ is already defined");
    case("(macro (f ...) 1)", "...", "~...~ can't be used here");
    case(
      "(macro (f a ... b ...) 1)",
      "...",
      "only one ~...~ is allowed here",
    );
    case(
      "(macro (f a ...) a)",
      "a",
      "~a~ can match several values, follow it with ~...~",
    );
    case("(macro (f a) [a ...])", "...", "~...~ can't be used here");
    case(
      "(macro (f a ...) [(a ...) ...])",
      "...",
      "~...~ can't be used here",
    );
    case("(macro (f) ,1)", ",1", "code can't run in a macro yet");
    case(
      "(macro (f) 1) f",
      "f",
      "~f~ is a macro and can't be used as a value",
    );
    case(
      "(fn () (macro (f) 1))",
      "(macro (f) 1)",
      "~macro~ can only be used at the top of a file",
    );
    case("(macro (f a) 1) (f)", "(f)", "expected ~(f a)~");
    case(
      "(macro f (f) => 1 (f [a]) => a) (f 1)",
      "(f 1)",
      "expected ~(f)~ or ~(f [a])~",
    );
    case("(macro (f) (f)) (f)", "(f)", "macros expand too deeply");
    case("(macro (f) (f) (f)) (f)", "(f)", "macros expand too deeply");
    case(
      "(macro (f) [(f) (f)]) (f)",
      "(f)",
      "macros expand too deeply",
    );
    case(
      "(macro (f a) (f [a])) (f 1)",
      "(f 1)",
      "macros expand too deeply",
    );
    case(
      "(macro (f a) (f (a a))) (f 1)",
      "(f 1)",
      "macros expand to too much code",
    );
    case(
      "(macro (f a ... & [b ...]) [[a b] ...]) (f 1 & [2 3])",
      "(f 1 & [2 3])",
      "values repeated together must have the same length",
    );
    case(
      "(fn ([a & b c]) 1)",
      "& b",
      "~&~ must come last in a pattern",
    );
    case(
      "(fn ((or a b)) 1)",
      "(or a b)",
      "patterns inside ~or~ must bind the same names",
    );
    case("(fn (a: b) 1)", "b", "~b~ is not defined");
    case(
      "(fn (a: 1 b) 1)",
      "b",
      "parameters go in order: names, ~& rest~, then labels",
    );
    case("(fn (else) 1)", "else", "~else~ can't be used as a name");
    case("(set! + 1)", "+", "~+~ can't be assigned");
    for (source, text) in [
      ("(fn (a: a) 1)", "a"),
      ("(fn (a: b b: 1) 1)", "b"),
      ("(fn (a: (fn () b) b: 1) 1)", "b"),
      ("(fn ((when a b) b) 1)", "b"),
      ("(struct Foo a: b b: 1)", "b"),
      ("(match [1] [(when a b) b] => 1)", "b"),
      ("(match 1 (or [a b] [(when a b) b]) => 1)", "b"),
      ("(let ([(when a b) b] 1) 1)", "b"),
      ("(for ([(when a b) b] []) 1)", "b"),
      ("(define [(when a b) b] 1)", "b"),
      ("(fn () (define [(when a b) b] 1) 1)", "b"),
    ] {
      case(
        source,
        text,
        &format!("~{text}~ is used before its definition"),
      );
    }
    for source in [
      "{a: 1 a: 2}",
      "'{a: 1 a: 2}",
      "`{a: 1 a: 2}",
      "(with 1 a: 1 a: 2)",
    ] {
      case(source, "a:", "this key is given more than once");
    }
    case("([1] 2)", "[1]", "lists and maps can't be called");
    case("`{a: ,@[1]}", ",@[1]", "~,@~ can't be used here");
    case("()", "()", "~()~ has nothing to call");
    case("(export x)", "x", "~x~ is not defined");
    case(
      "(import foo bar)",
      "bar",
      "expected ~(import path/name as: name only: [name ...])~",
    );
  }

  #[test]
  fn index() {
    #[track_caller]
    fn case(source: &str, expected: &[(&str, SymbolKind, &[usize])]) {
      let module = fy_syntax::parse("foo", source).unwrap();

      let index =
        analyze(&module, Origin::Main, &mut TestEnvironment::default()).index;

      assert_eq!(
        index
          .symbols
          .entries()
          .map(|(id, symbol)| {
            let spans = index
              .occurrences
              .iter()
              .filter(|occurrence| occurrence.referent == Referent::Symbol(id))
              .map(|occurrence| occurrence.span)
              .inspect(|span| assert_eq!(span.text(source), symbol.name))
              .map(|span| span.start)
              .collect::<Vec<usize>>();

            (symbol.name.as_str(), symbol.kind.clone(), spans)
          })
          .collect::<Vec<(&str, SymbolKind, Vec<usize>)>>(),
        expected
          .iter()
          .map(|(name, kind, spans)| (*name, kind.clone(), spans.to_vec()))
          .collect::<Vec<(&str, SymbolKind, Vec<usize>)>>(),
        "{source}"
      );
    }

    case(
      "(define (f x) (+ x bar)) (f 1)",
      &[
        ("f", SymbolKind::Function, &[26]),
        ("x", SymbolKind::Variable, &[11, 17]),
      ],
    );
    case(
      "(let (x 1) (let (x x) x))",
      &[
        ("x", SymbolKind::Variable, &[6, 19]),
        ("x", SymbolKind::Variable, &[17, 22]),
      ],
    );
    case(
      "(define [a] [1]) (set! a a)",
      &[("a", SymbolKind::Variable, &[9, 23, 25])],
    );
    case(
      "(struct Foo a) (Foo? Foo)",
      &[
        ("Foo", SymbolKind::Structure, &[16, 21]),
        ("a", SymbolKind::Field, &[12]),
      ],
    );
    case(
      "(import foo) foo.bar",
      &[("foo", SymbolKind::Module { path: "foo".into() }, &[13])],
    );
    case(
      "(define (f) 1) (macro (m a) (let (f f b (f a)) \"{f}{(a f:)}\"))",
      &[
        ("m", SymbolKind::Macro, &[]),
        ("f", SymbolKind::Function, &[36]),
      ],
    );
    case(
      "(fn (a b: 1) (a b:))",
      &[
        ("a", SymbolKind::Variable, &[5, 14]),
        ("b", SymbolKind::Label, &[16]),
      ],
    );
  }

  #[test]
  fn templates() {
    #[track_caller]
    fn case(template: &str, expected: &str) {
      let source =
        format!("(define f 1) (struct Foo x) (macro (m a b ...) {template})");

      let module = fy_syntax::parse("foo", &source).unwrap();

      let index =
        analyze(&module, Origin::Main, &mut TestEnvironment::default()).index;

      let start = source.find(template).unwrap();

      let marks = (start..start + template.len())
        .map(|offset| {
          if index
            .occurrences
            .iter()
            .any(|occurrence| occurrence.span.start == offset)
          {
            '^'
          } else {
            ' '
          }
        })
        .collect::<String>();

      assert_eq!(marks.trim_end(), expected, "{template}");
    }

    case("(f [f {x: f f:} & f] f.x)", " ^  ^     ^ ^     ^  ^");
    case("a b ... f", "        ^");
    case("(let (x f f f) f)", "        ^   ^");
    case("(let (a f b ...) f)", "        ^        ^");
    case("(let f (x f) f)", "");
    case("(let x (x f) f)", "          ^  ^");
    case("(for (x f) f)", "        ^  ^");
    case("(fn (x y: f) f)", "          ^  ^");
    case("(fn (f x: f) f)", "");
    case("(match f f => f _ => f)", "       ^             ^");
    case(
      "(match f (when (Foo x) (= x f)) => f)",
      "       ^        ^           ^      ^",
    );
    case(
      "(try f (catch (or f [f]) => f x => f) (finally f))",
      "     ^                             ^           ^",
    );
    case("(define (x f) f) (x f)", "                    ^");
    case("(when f (define f 1) f)", "      ^");
    case("(define f 1) f", "");
    case("'f `(f ,f ,@f) (quote f)", "        ^   ^");
    case("\"f{f}\"", "   ^");
    case("(: f f) (. f f)", "     ^     ^");
    case(
      "(macro (x f) f) (macro (x) f)",
      "                           ^",
    );
    case("(struct Bar f y: f)", "                 ^");
  }

  #[test]
  fn recovery() {
    let module = fy_syntax::parse("foo", "(fn (x) (+ a (if x)) x b)").unwrap();

    assert_eq!(
      analyze(&module, Origin::Main, &mut TestEnvironment::default())
        .errors
        .into_iter()
        .map(|error| error.kind.to_string())
        .collect::<Vec<String>>(),
      [
        "`a` is not defined",
        "expected `(if test then else)`",
        "`b` is not defined",
      ]
    );
  }
}
