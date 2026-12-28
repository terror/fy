use super::*;

#[derive(Default)]
pub(crate) struct Progress {
  pub(crate) checks: Cell<u64>,
  pub(crate) end: Cell<Option<u64>>,
  pub(crate) interrupted: Cell<bool>,
  pub(crate) work: Cell<usize>,
}

impl Progress {
  pub(crate) fn advance(&self) -> bool {
    self.checks.set(self.checks.get() + 1);

    !self.is_over()
  }

  pub(crate) fn finish(&self) {
    self.end.set(Some(self.checks.get()));
  }

  pub(crate) fn is_over(&self) -> bool {
    self.end.get() == Some(self.checks.get())
  }

  fn swap(&self, other: &Self) {
    self.checks.swap(&other.checks);
    self.end.swap(&other.end);
    self.interrupted.swap(&other.interrupted);
    self.work.swap(&other.work);
  }

  pub(crate) fn without<T>(&self, f: impl FnOnce() -> T) -> T {
    let other = Self::default();

    self.swap(&other);

    let value = f();

    self.swap(&other);

    value
  }
}
