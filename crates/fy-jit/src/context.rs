use super::*;

#[repr(C)]
pub(crate) struct Context {
  pub(crate) base: usize,
  pub(crate) constants: *const u64,
  pub(crate) entries: *const Entry,
  pub(crate) entries_length: usize,
  pub(crate) floor: usize,
  pub(crate) frames: *mut Frame,
  pub(crate) frames_length: usize,
  pub(crate) frames_limit: usize,
  pub(crate) globals: *mut u64,
  pub(crate) heap: usize,
  pub(crate) heap_limit: usize,
  pub(crate) heap_next: usize,
  pub(crate) host: *mut c_void,
  pub(crate) panic: Option<Box<dyn Any + Send>>,
  pub(crate) position: usize,
  pub(crate) prototype: usize,
  pub(crate) roots: *mut u64,
  pub(crate) roots_length: usize,
  pub(crate) roots_limit: usize,
}

impl Context {
  pub(crate) fn load_heap(&mut self, memory: Memory) {
    let Memory { base, limit, words } = memory;

    let base = usize::try_from(base).unwrap();

    self.heap = (words.as_mut_ptr() as usize)
      .wrapping_sub(base.wrapping_mul(size_of::<u64>()));

    self.heap_limit = base + words.capacity().min(limit);
    self.heap_next = base + words.len();
  }

  #[expect(unsafe_code)]
  pub(crate) fn store_heap(&self, memory: Memory) {
    let Memory { base, words, .. } = memory;

    let length = self.heap_next - usize::try_from(base).unwrap();

    assert!(length <= words.capacity());

    unsafe {
      words.set_len(length);
    }
  }
}
