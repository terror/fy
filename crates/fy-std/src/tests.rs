use super::*;

#[derive(Clone, Default)]
pub struct Tests(Rc<RefCell<Vec<(String, Root)>>>);

impl Tests {
  pub fn package(&self) -> Package {
    let tests = self.0.clone();

    test().raw_function("add-test", move |scope, arguments| {
      let [name, body] = fy_runtime::arguments(arguments)?;

      let name = scope.extract::<String>(name)?;

      tests.borrow_mut().push((name, scope.root(body)));

      scope.value(())
    })
  }

  pub fn run(
    &self,
    scope: &mut Scope,
    file: &str,
    mut report: impl FnMut(&str, Result),
  ) {
    for (name, body) in self.0.take() {
      scope.scope(|scope| {
        let body = scope.handle(&body);

        if scope.file(body) == Some(file) {
          report(&name, scope.call(body, &[]).map(|_| ()));
        }
      });
    }
  }
}
