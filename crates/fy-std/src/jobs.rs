use super::*;

#[derive(Clone, Default)]
pub(crate) struct Jobs(Rc<RefCell<Vec<Job>>>);

impl Jobs {
  pub(crate) fn add(&self, job: Job) -> usize {
    let mut jobs = self.0.borrow_mut();

    jobs.push(job);

    jobs.len() - 1
  }

  pub(crate) fn with<T>(
    &self,
    id: usize,
    use_job: impl FnOnce(&mut Job) -> Result<T, String>,
  ) -> Result<T, String> {
    self
      .0
      .borrow_mut()
      .get_mut(id)
      .ok_or_else(|| format!("there is no command {id}"))
      .and_then(use_job)
  }
}
