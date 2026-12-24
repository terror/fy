use super::*;

#[derive(Clone, Debug, Default)]
pub struct Interrupt(Arc<AtomicBool>);

impl Interrupt {
  pub(crate) fn is_triggered(&self) -> bool {
    self.0.load(atomic::Ordering::Relaxed)
  }

  pub fn trigger(&self) {
    self.0.store(true, atomic::Ordering::Relaxed);
  }
}
