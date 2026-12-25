use super::*;

pub fn analyze<E: Environment>(
  module: &Module,
  origin: Origin,
  environment: &mut E,
) -> Analysis<E::Error> {
  Analyzer::new(environment, Namespace::default(), origin, true)
    .analyze(module, &[])
    .1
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
  ) = Analyzer::new(environment, namespace, script.origin.clone(), false)
    .analyze(module, locals);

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
}
