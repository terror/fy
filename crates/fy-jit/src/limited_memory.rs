use super::*;

pub(crate) struct LimitedMemory {
  memory: SystemMemoryProvider,
  remaining: usize,
}

impl LimitedMemory {
  const PAGE: usize = 1 << 14;

  pub(crate) fn new(capacity: usize) -> Self {
    Self {
      memory: SystemMemoryProvider::new(),
      remaining: capacity,
    }
  }
}

impl JITMemoryProvider for LimitedMemory {
  fn allocate(
    &mut self,
    size: usize,
    align: u64,
    kind: JITMemoryKind,
  ) -> io::Result<*mut u8> {
    self.remaining = self
      .remaining
      .checked_sub(size.next_multiple_of(Self::PAGE))
      .ok_or(io::ErrorKind::OutOfMemory)?;

    self.memory.allocate(size, align, kind)
  }

  fn finalize(&mut self, protection: BranchProtection) -> ModuleResult<()> {
    self.memory.finalize(protection)
  }

  #[expect(unsafe_code)]
  unsafe fn free_memory(&mut self) {
    unsafe {
      self.memory.free_memory();
    }
  }
}
