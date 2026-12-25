use super::*;

pub(crate) struct Class {
  pub(crate) members: BTreeMap<String, Member>,
  pub(crate) name: String,
  pub(crate) type_id: Option<TypeId>,
}

impl Class {
  pub(crate) fn entry(&self) -> Entry {
    Entry::Type {
      members: self
        .members
        .iter()
        .map(|(name, member)| (name.clone(), member.shape()))
        .collect(),
      name: self.name.clone(),
    }
  }

  pub(crate) fn member(&self, name: &str) -> Result<&Member> {
    self.members.get(name).context(error::UndefinedMember {
      class: &self.name,
      name,
    })
  }
}
