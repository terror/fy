use super::*;

#[derive(Default)]
pub(crate) struct Suspension {
  pub(crate) busy: bool,
  pub(crate) caught: Option<(Root, Error)>,
  pub(crate) fuel: Cell<Option<u64>>,
  pub(crate) handlers: Vec<Handler>,
  pub(crate) progress: Progress,
  pub(crate) tape: Tape,
}

impl Suspension {
  pub(crate) fn swap(vm: &mut Vm, state: &mut Self) {
    mem::swap(&mut vm.busy, &mut state.busy);
    mem::swap(&mut vm.caught, &mut state.caught);
    mem::swap(&mut vm.store.meter.fuel, &mut state.fuel);
    mem::swap(&mut vm.handlers, &mut state.handlers);
    mem::swap(&mut vm.store.meter.progress, &mut state.progress);
    mem::swap(&mut vm.tape, &mut state.tape);
  }
}
