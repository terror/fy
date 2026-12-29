use super::*;

#[derive(Clone, Default)]
pub(crate) struct Patterns(Rc<RefCell<HashMap<String, Regex>>>);

impl Patterns {
  const LIMIT: usize = 256;

  pub(crate) fn get(&self, pattern: &str) -> Result<Regex, regex::Error> {
    if let Some(regex) = self.0.borrow().get(pattern) {
      return Ok(regex.clone());
    }

    let regex = Regex::new(pattern)?;

    let mut patterns = self.0.borrow_mut();

    if patterns.len() == Self::LIMIT {
      patterns.clear();
    }

    patterns.insert(pattern.into(), regex.clone());

    Ok(regex)
  }
}
