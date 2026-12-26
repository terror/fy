use super::*;

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(transparent)]
pub struct Levels(BTreeMap<String, Level>);

impl Levels {
  pub fn get(&self, lint: &str) -> Level {
    self
      .0
      .get(lint)
      .or_else(|| self.0.get("all"))
      .copied()
      .unwrap_or_default()
  }
}

impl FromIterator<(String, Level)> for Levels {
  fn from_iter<T: IntoIterator<Item = (String, Level)>>(iter: T) -> Self {
    Self(iter.into_iter().collect())
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn get() {
    #[track_caller]
    fn case(levels: &[(&str, Level)], lint: &str, expected: Level) {
      let levels = levels
        .iter()
        .map(|(name, level)| ((*name).into(), *level))
        .collect::<Levels>();

      assert_eq!(levels.get(lint), expected);
    }

    case(&[], "foo", Level::Warning);
    case(&[("foo", Level::Off)], "foo", Level::Off);
    case(&[("all", Level::Error)], "foo", Level::Error);
    case(
      &[("all", Level::Error), ("foo", Level::Off)],
      "foo",
      Level::Off,
    );
  }
}
