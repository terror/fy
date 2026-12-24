use super::*;

type Callable = dyn for<'scope, 'env> Fn(
  &mut Scope<'scope, 'env>,
  &[Handle<'scope>],
) -> Result<Handle<'scope>>;

#[derive(Clone)]
pub(crate) struct Native(Rc<Callable>);

impl Native {
  pub(crate) fn call<'scope>(
    &self,
    scope: &mut Scope<'scope, '_>,
    arguments: &[Handle<'scope>],
  ) -> Result<Handle<'scope>> {
    self.0(scope, arguments)
  }

  pub(crate) fn new(
    f: impl for<'scope, 'env> Fn(
      &mut Scope<'scope, 'env>,
      &[Handle<'scope>],
    ) -> Result<Handle<'scope>>
    + 'static,
  ) -> Self {
    Self(Rc::new(f))
  }
}
