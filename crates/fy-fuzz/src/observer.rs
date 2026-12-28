use super::*;

pub(crate) struct Observer;

impl Monitor for Observer {
  fn pause(
    &self,
    scope: &mut Scope,
    _error: &Error,
    calls: &[Call],
  ) -> Restart {
    let values = |variables: &[Variable]| {
      variables
        .iter()
        .map(|Variable { name, value, .. }| (name.clone(), value.clone()))
        .collect::<Vec<(String, String)>>()
    };

    for call in calls {
      for Variable { name, .. } in &call.variables {
        scope
          .evaluate(
            Context::Call(call),
            "bar",
            &format!("{name} (set! {name} {name})"),
          )
          .ok();
      }

      assert_eq!(values(&scope.variables(call)), values(&call.variables));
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
