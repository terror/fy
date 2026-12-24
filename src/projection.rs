use super::*;

type Callable = dyn for<'a> Fn(&'a mut dyn Any) -> &'a mut dyn Any;

#[derive(Clone)]
pub(crate) struct Projection(Rc<Callable>);

impl Projection {
  pub(crate) fn apply<'a>(&self, value: &'a mut dyn Any) -> &'a mut dyn Any {
    self.0(value)
  }

  pub(crate) fn new(
    f: impl for<'a> Fn(&'a mut dyn Any) -> &'a mut (dyn Any + 'static) + 'static,
  ) -> Self {
    Self(Rc::new(f))
  }
}
