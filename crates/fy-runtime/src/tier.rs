use super::*;

pub(crate) struct Tier {
  capacity: usize,
  counts: Vec<u32>,
  jit: Option<Rc<Jit>>,
  threshold: Option<u32>,
}

impl Tier {
  pub(crate) fn accepts(&self, prototype: &Prototype) -> bool {
    self
      .jit
      .as_ref()
      .is_some_and(|jit| jit.is_accepted(prototype))
  }

  pub(crate) fn compile(
    &mut self,
    id: PrototypeId,
    prototypes: &Table<PrototypeId, Rc<Prototype>>,
    heights: &BTreeMap<Address, usize>,
    constants: &[Value],
  ) {
    let jit = self.jit.as_mut().unwrap();

    Rc::get_mut(jit)
      .unwrap()
      .compile(id, prototypes, heights, constants);
  }

  pub(crate) fn heat<H: Host>(
    &mut self,
    id: PrototypeId,
    layout: Layout,
  ) -> bool {
    if self.counts.len() <= id.index() {
      self.counts.resize(id.index() + 1, 0);
    }

    let count = &mut self.counts[id.index()];

    if Some(*count) > self.threshold {
      return false;
    }

    *count += 1;

    if Some(*count) <= self.threshold {
      return false;
    }

    if self.jit.is_none() {
      self.jit = Jit::new::<H>(layout, self.capacity).map(Rc::new);
    }

    if self.jit.is_none() {
      self.threshold = None;
    }

    self.jit.is_some()
  }

  pub(crate) fn is_enabled(&self) -> bool {
    self.threshold.is_some()
  }

  pub(crate) fn is_entry(&self, frame: &Frame) -> bool {
    self.jit.as_ref().is_some_and(|jit| jit.is_entry(frame))
  }

  pub(crate) fn jit(&self) -> Rc<Jit> {
    self.jit.clone().unwrap()
  }

  pub(crate) fn new(threshold: Option<u32>) -> Self {
    Self {
      capacity: Jit::CAPACITY,
      counts: Vec::new(),
      jit: None,
      threshold,
    }
  }
}

#[cfg(all(test, not(miri)))]
mod tests {
  use {super::*, pretty_assertions::assert_eq};

  #[test]
  fn refused_functions_are_interpreted() {
    #[track_caller]
    fn case(capacity: usize, expected: Option<bool>) {
      let mut vm = Vm::new();

      vm.tier.capacity = capacity;

      vm.scope(|scope| {
        let value = scope.run("foo", "(define (foo) 1) (foo)").unwrap();

        assert_eq!(scope.extract::<i64>(value).unwrap(), 1);
      });

      assert_eq!(vm.tier.jit.map(|jit| jit.is_full()), expected);
    }

    case(0, None);
    case(1 << 14, Some(true));
    case(Jit::CAPACITY, Some(false));
  }
}
