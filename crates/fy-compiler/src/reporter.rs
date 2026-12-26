use super::*;

pub(crate) struct Reporter {
  errors: Vec<CompileError>,
}

impl Reporter {
  pub(crate) fn finish(mut self) -> Vec<CompileError> {
    self
      .errors
      .sort_by_key(|error| (error.span.start, error.span.end));

    self.errors.dedup();

    self.errors
  }

  pub(crate) fn new() -> Self {
    Self { errors: Vec::new() }
  }

  pub(crate) fn report(&mut self, error: CompileError) {
    let repeated = error.expansion.is_some()
      && self
        .errors
        .iter()
        .any(|known| known.kind == error.kind && known.span == error.span);

    if !repeated {
      self.errors.push(error);
    }
  }
}
