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

  if let Some((_, failure)) = failures.into_iter().next() {
    return Err(Failure::Import(failure));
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

pub fn heights<E: Environment>(
  environment: &E,
  prototype: &Prototype,
) -> Result<BTreeMap<Address, usize>, VerifyError> {
  Verifier::heights(environment, prototype)
}

pub fn usage(name: &str) -> Option<&'static str> {
  CoreForm::from_name(name).map(CoreForm::usage)
}
