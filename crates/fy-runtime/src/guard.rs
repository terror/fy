pub(crate) struct Guard<'a, S, T> {
  pub(crate) state: S,
  swap: fn(&mut T, &mut S),
  pub(crate) target: &'a mut T,
}

impl<'a, S, T> Guard<'a, S, T> {
  pub(crate) fn new(
    target: &'a mut T,
    state: S,
    swap: fn(&mut T, &mut S),
  ) -> Self {
    let mut guard = Self {
      state,
      swap,
      target,
    };

    guard.swap();

    guard
  }

  fn swap(&mut self) {
    (self.swap)(self.target, &mut self.state);
  }
}

impl<S, T> Drop for Guard<'_, S, T> {
  fn drop(&mut self) {
    self.swap();
  }
}
