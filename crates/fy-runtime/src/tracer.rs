use super::*;

pub(crate) struct Tracer {
  last: Option<(usize, PrototypeId, usize, Address)>,
  lines: BTreeMap<PrototypeId, Table<Address, Option<usize>>>,
  pub(crate) steps: u64,
  target: Option<u64>,
}

impl Tracer {
  pub(crate) fn advance(
    &mut self,
    frames: usize,
    id: PrototypeId,
    prototype: &Prototype,
    address: Address,
  ) -> bool {
    let line = self
      .lines
      .entry(id)
      .or_insert_with(|| Self::lines(prototype))[address];

    let Some(line) = line else {
      return false;
    };

    let continues = self.last.is_some_and(|last| {
      (last.0, last.1, last.2) == (frames, id, line) && address > last.3
    });

    self.last = Some((frames, id, line, address));

    if continues {
      return false;
    }

    self.steps += 1;

    self.target == Some(self.steps)
  }

  fn lines(prototype: &Prototype) -> Table<Address, Option<usize>> {
    let starts = prototype
      .script
      .text
      .match_indices('\n')
      .map(|(index, _)| index)
      .collect::<Vec<usize>>();

    let mut lines = Table::default();

    for span in &prototype.spans {
      lines.push(
        (span.start < span.end)
          .then(|| starts.partition_point(|start| *start < span.start)),
      );
    }

    lines
  }

  pub(crate) fn new(target: Option<u64>) -> Self {
    Self {
      last: None,
      lines: BTreeMap::new(),
      steps: 0,
      target,
    }
  }
}
