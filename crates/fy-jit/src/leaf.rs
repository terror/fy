use super::*;

#[expect(unsafe_code)]
pub(crate) extern "C" fn leaf<H: Host>(
  context: *mut Context,
  base: *const u64,
  place: u64,
  length: usize,
  left: u64,
  right: u64,
  last: u64,
) -> u64 {
  let context = unsafe { &mut *context };

  let host = unsafe { &mut *context.host.cast::<H>() };

  let window = unsafe { slice::from_raw_parts(base.sub(1), length + 1) };

  let address =
    Address::new(usize::try_from(place & u64::from(u32::MAX)).unwrap());

  let prototype =
    PrototypeId::new(usize::try_from(place >> u32::BITS).unwrap());

  context.store_heap(host.memory());

  let result = panic::catch_unwind(AssertUnwindSafe(|| {
    host.leaf(prototype, address, window, [left, right, last])
  }));

  context.load_heap(host.memory());

  match result {
    Err(payload) => {
      context.panic = Some(payload);
      Jit::FAILED
    }
    Ok(value) => value.unwrap_or(Jit::FAILED),
  }
}
