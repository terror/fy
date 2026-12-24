use super::*;

#[derive(Clone, Default)]
pub(crate) struct Switch(Arc<Mutex<Current>>);

impl Switch {
  pub(crate) fn close(&self) {
    let mut current = self.0.lock().unwrap();

    current.closed = true;
    current.interrupt.trigger();
  }

  pub(crate) fn replace(&self, interrupt: Interrupt) -> Interrupt {
    let mut current = self.0.lock().unwrap();

    if current.closed {
      interrupt.trigger();
    }

    mem::replace(&mut current.interrupt, interrupt)
  }

  pub(crate) fn trigger(&self) {
    self.0.lock().unwrap().interrupt.trigger();
  }
}
