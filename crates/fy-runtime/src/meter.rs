use super::*;

#[derive(Default)]
pub(crate) struct Meter {
  pub(crate) fuel: Cell<Option<u64>>,
  pub(crate) interrupt: Option<Interrupt>,
  pub(crate) work: Cell<usize>,
}

impl Meter {
  const WORK: usize = 1 << 10;

  pub(crate) fn check_interrupt(&self) -> Result {
    ensure! {
      !self.interrupt.as_ref().is_some_and(Interrupt::is_triggered),
      error::Interrupted,
    }

    Ok(())
  }

  pub(crate) fn spend(&self, amount: u64) -> Result {
    let Some(fuel) = self.fuel.get() else {
      return Ok(());
    };

    self.fuel.set(Some(fuel.saturating_sub(amount)));

    ensure!(fuel >= amount, error::OutOfFuel);

    Ok(())
  }

  pub(crate) fn unmetered<T>(&self, f: impl FnOnce() -> T) -> T {
    let (fuel, work) = (self.fuel.take(), self.work.get());

    let value = f();

    self.fuel.set(fuel);
    self.work.set(work);

    value
  }

  pub(crate) fn work(&self, steps: usize) -> Result {
    let work = self.work.get() + steps;

    self.work.set(work % Self::WORK);

    if work < Self::WORK {
      return Ok(());
    }

    self.check_interrupt()?;

    self.spend(u64::try_from(work / Self::WORK).unwrap())
  }
}
