use super::*;

pub(crate) struct Tier {
  counts: Vec<u32>,
  jit: Option<Rc<Jit>>,
  threshold: Option<u32>,
}

impl Tier {
  pub(crate) fn compile(
    &mut self,
    id: PrototypeId,
    prototype: &Prototype,
    heights: &BTreeMap<Address, usize>,
    constants: &[Value],
  ) {
    let jit = self.jit.as_mut().unwrap();

    Rc::get_mut(jit)
      .unwrap()
      .compile(id, prototype, heights, constants);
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
      self.jit = Jit::new::<H>(layout).map(Rc::new);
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
      counts: Vec::new(),
      jit: None,
      threshold,
    }
  }
}
