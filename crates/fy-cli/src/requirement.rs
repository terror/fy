use super::*;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Requirement {
  pub(crate) commit: Commit,
  pub(crate) from: String,
  pub(crate) version: Option<String>,
}

impl Requirement {
  pub(crate) fn label(&self) -> &str {
    self.version.as_deref().unwrap_or(self.commit.short())
  }
}

impl Display for Requirement {
  fn fmt(&self, f: &mut Formatter) -> fmt::Result {
    let quote =
      |text: &str| DatumKind::String(vec![Segment::Text(text.into())]);

    write!(f, "{{from: {}", quote(&self.from))?;

    if let Some(version) = &self.version {
      write!(f, " version: {}", quote(version))?;
    }

    write!(f, " commit: {}}}", quote(&self.commit.to_string()))
  }
}
