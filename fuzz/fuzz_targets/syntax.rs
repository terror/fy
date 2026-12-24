#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|source: &str| fy_fuzz::syntax(source));
