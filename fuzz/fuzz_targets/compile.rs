#![no_main]

use {
  fy_fuzz::{Check, generate},
  libfuzzer_sys::fuzz_target,
};

fuzz_target!(|input: &[u8]| Check::Compile.run(&generate(input)));
