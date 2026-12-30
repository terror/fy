use super::*;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Commit(String);

impl Commit {
  pub(crate) fn short(&self) -> &str {
    &self.0[..7]
  }
}

impl Display for Commit {
  fn fmt(&self, f: &mut Formatter) -> fmt::Result {
    self.0.fmt(f)
  }
}

impl FromStr for Commit {
  type Err = Error;

  fn from_str(s: &str) -> Result<Self> {
    ensure! {
      matches!(s.len(), 40 | 64) && s.bytes().all(|b| b.is_ascii_hexdigit()),
      error::InvalidCommit { commit: s },
    }

    Ok(Self(s.into()))
  }
}
