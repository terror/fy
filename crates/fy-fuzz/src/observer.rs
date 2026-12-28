use super::*;

pub(crate) struct Observer;

impl Monitor for Observer {
  fn pause(
    &self,
    scope: &mut Scope,
    _error: &Error,
    calls: &[Call],
  ) -> Restart {
    for call in calls {
      for variable in &call.variables {
        scope
          .evaluate(Context::Call(call), "bar", &variable.name)
          .ok();
      }
    }

    Restart::Abort
  }

  fn poll(&self, scope: &mut Scope) {
    let result =
      scope.evaluate(Context::Main, "bar", "(map [1 2] (fn (x) [x]))");

    assert!(
      matches!(result, Ok(_) | Err(Error::OutOfMemory { .. })),
      "{result:?}"
    );
  }
}
