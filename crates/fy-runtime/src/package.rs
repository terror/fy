use super::*;

#[derive(Clone)]
pub struct Package {
  pub(crate) functions: Vec<(String, Native)>,
  name: String,
  source: String,
}

impl Package {
  #[must_use]
  pub fn function<Signature>(
    self,
    name: &str,
    function: impl Function<Signature>,
  ) -> Self {
    self.raw_function(name, move |scope, arguments| {
      function.call(scope, arguments)
    })
  }

  pub fn functions(&self) -> impl Iterator<Item = &str> {
    self.functions.iter().map(|(name, _)| name.as_str())
  }

  pub fn name(&self) -> &str {
    &self.name
  }

  pub fn new(name: &str, source: &str) -> Self {
    Self {
      functions: Vec::new(),
      name: name.into(),
      source: source.into(),
    }
  }

  #[must_use]
  pub fn raw_function(
    mut self,
    name: &str,
    function: impl for<'scope, 'env> Fn(
      &mut Scope<'scope, 'env>,
      &[Handle<'scope>],
    ) -> Result<Handle<'scope>>
    + 'static,
  ) -> Self {
    self.functions.push((name.into(), Native::new(function)));
    self
  }

  pub fn source(&self) -> &str {
    &self.source
  }
}
