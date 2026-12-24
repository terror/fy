#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|input: (&str, u16, u8, &str)| {
  let (source, start, length, text) = input;

  let start = usize::from(start);

  fy_fuzz::edit(source, start, start + usize::from(length), text);
});
