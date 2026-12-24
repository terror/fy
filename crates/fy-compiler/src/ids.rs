id!(Address);
id!(CallId);
id!(CaptureId);
id!(ConstantId);
id!(EntriesId);
id!(FieldId);
id!(GlobalId);
id!(NameId);
id!(PrototypeId);
id!(Slot);
id!(StructureId);
id!(SymbolId);

impl Address {
  pub const UNPATCHED: Self = Self(u32::MAX);

  #[inline]
  #[must_use]
  pub fn next(self) -> Self {
    Self(self.0 + 1)
  }

  #[inline]
  #[must_use]
  pub fn previous(self) -> Self {
    Self(self.0 - 1)
  }
}

impl Slot {
  pub(crate) fn next(self) -> Self {
    Self(self.0 + 1)
  }
}
