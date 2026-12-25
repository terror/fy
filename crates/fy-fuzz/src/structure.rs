use super::*;

#[derive(Debug)]
pub(crate) struct Structure {
  pub(crate) fields: Vec<String>,
  pub(crate) frame: Rc<Frame>,
  pub(crate) labels: Vec<Datum>,
  pub(crate) name: String,
}

impl Structure {
  pub(crate) fn position(&self, name: &str) -> Result<usize> {
    self
      .fields
      .iter()
      .position(|field| field == name)
      .map_or_else(
        || {
          Raised::error(format!(
            "`{}` has no field or method `{name}`",
            self.name
          ))
        },
        Ok,
      )
  }

  pub(crate) fn positional(&self) -> usize {
    self.fields.len() - self.labels.len()
  }
}
