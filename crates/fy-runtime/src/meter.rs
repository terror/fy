use super::*;

pub(crate) struct Meter {
  pub(crate) fuel: Cell<Option<u64>>,
  pub(crate) interrupt: Option<Interrupt>,
  pub(crate) progress: Progress,
  vm: u64,
}

impl Meter {
  const WORK: usize = 1 << 10;

  pub(crate) fn advance(&self) -> Result {
    ensure!(self.progress.advance(), error::Interrupted { vm: self.vm });

    Ok(())
  }

  pub(crate) fn check_interrupt(&self) -> Result {
    let is_triggered =
      self.interrupt.as_ref().is_some_and(Interrupt::is_triggered);

    if is_triggered {
      self.progress.interrupted.set(true);
    }

    ensure!(!is_triggered, error::Interrupted { vm: self.vm });

    Ok(())
  }

  pub(crate) fn new(vm: u64) -> Self {
    Self {
      fuel: Cell::default(),
      interrupt: None,
      progress: Progress::default(),
      vm,
    }
  }

  pub(crate) fn spend(&self, amount: u64) -> Result {
    let Some(fuel) = self.fuel.get() else {
      return Ok(());
    };

    self.fuel.set(Some(fuel.saturating_sub(amount)));

    ensure!(fuel >= amount, error::OutOfFuel { vm: self.vm });

    Ok(())
  }

  pub(crate) fn unmetered<T>(&self, f: impl FnOnce() -> T) -> T {
    let fuel = self.fuel.take();

    let value = self.progress.without(f);

    self.fuel.set(fuel);

    value
  }

  pub(crate) fn work(&self, steps: usize) -> Result {
    let work = self.progress.work.get() + steps;

    self.progress.work.set(work % Self::WORK);

    if work < Self::WORK {
      return Ok(());
    }

    self.advance()?;

    self.check_interrupt()?;

    self.spend(u64::try_from(work / Self::WORK).unwrap())
  }
}
