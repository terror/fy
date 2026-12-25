use super::*;

type Write = dyn FnMut(Entry) -> io::Result<()>;

pub(crate) struct Recorder {
  pub(crate) inside: bool,
  limits: (Option<u64>, Option<usize>),
  loans: Vec<(String, usize)>,
  write: Box<Write>,
}

impl Recorder {
  pub(crate) fn limits(
    &mut self,
    fuel: Option<u64>,
    memory: Option<usize>,
  ) -> Result {
    if fuel.is_none() && self.limits == (fuel, memory) {
      return Ok(());
    }

    self.limits = (fuel, memory);

    self.record(Entry::Limits { fuel, memory })
  }

  pub(crate) fn loans(&mut self, loans: Vec<(String, usize)>) -> Result {
    if self.loans == loans {
      return Ok(());
    }

    self.loans.clone_from(&loans);

    self.record(Entry::Loans(loans))
  }

  pub(crate) fn new(
    write: impl FnMut(Entry) -> io::Result<()> + 'static,
  ) -> Self {
    Self {
      inside: false,
      limits: (None, None),
      loans: Vec::new(),
      write: Box::new(write),
    }
  }

  pub(crate) fn record(&mut self, entry: Entry) -> Result {
    (self.write)(entry).context(error::Record)
  }
}
