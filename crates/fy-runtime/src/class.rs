use super::*;

pub(crate) struct Class {
  pub(crate) members: BTreeMap<String, Member>,
  pub(crate) name: String,
}

impl Class {
  pub(crate) fn member(&self, name: &str) -> Result<&Member> {
    self.members.get(name).context(error::UndefinedMember {
      class: &self.name,
      name,
    })
  }
}
