use super::*;

pub fn compile<E: Environment>(
  script: &Rc<Script>,
  module: &Module,
  namespace: Namespace,
  environment: &mut E,
) -> Result<Program, Failure<E::Error>> {
  let (lambda, namespace) =
    Analyzer::new(environment, namespace).analyze(module)?;

  Ok(Program {
    namespace,
    prototype: Generator::generate(environment, lambda, script),
  })
}
