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
  pub(crate) host: *mut c_void,
  pub(crate) panic: Option<Box<dyn Any + Send>>,
  pub(crate) position: usize,
  pub(crate) prototype: usize,
  pub(crate) roots: *mut u64,
  pub(crate) roots_length: usize,
  pub(crate) roots_limit: usize,
}
