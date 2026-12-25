use std::{
  env,
  panic::{AssertUnwindSafe, catch_unwind},
  process::ExitCode,
  sync::atomic::{AtomicU64, Ordering},
  thread,
  time::{Duration, Instant},
};

type Check = (&'static str, fn(&[u8]));

const CHECKS: [Check; 6] = [
  ("agree", fy_fuzz::agree),
  ("collect", fy_fuzz::collect),
  ("compile", fy_fuzz::compile),
  ("expand", fy_fuzz::expand),
  ("observe", fy_fuzz::observe),
  ("replay", fy_fuzz::replay),
];

const SIZE: u64 = 2048;
const STACK: usize = 1 << 25;

fn input(seed: u64) -> Vec<u8> {
  let mut state = seed.wrapping_add(1).wrapping_mul(0x9e37_79b9_7f4a_7c15);

  let mut next = || {
    state ^= state << 13;
    state ^= state >> 7;
    state ^= state << 17;
    state
  };

  let length = next() % SIZE;

  (0..length).map(|_| next().to_le_bytes()[3]).collect()
}

fn main() -> ExitCode {
  let arguments = env::args().skip(1).collect::<Vec<String>>();

  let number = |index: usize, default| {
    arguments
      .get(index)
      .map_or(default, |argument| argument.parse::<u64>().unwrap())
  };

  let (seconds, first) = (number(0, 60), number(1, 0));

  let deadline = Instant::now() + Duration::from_secs(seconds);

  let failures = AtomicU64::new(0);

  let next = AtomicU64::new(first);

  thread::scope(|scope| {
    for _ in 0..thread::available_parallelism().unwrap().get() {
      let work = || {
        while Instant::now() < deadline {
          let seed = next.fetch_add(1, Ordering::Relaxed);

          let input = input(seed);

          for (name, check) in CHECKS {
            if catch_unwind(AssertUnwindSafe(|| check(&input))).is_err() {
              eprintln!("`{name}` failed with seed {seed}");
              failures.fetch_add(1, Ordering::Relaxed);
            }
          }
        }
      };

      thread::Builder::new()
        .stack_size(STACK)
        .spawn_scoped(scope, work)
        .unwrap();
    }
  });

  let failures = failures.into_inner();

  println!(
    "checked {} programs, {failures} failures",
    next.into_inner() - first
  );

  if failures == 0 {
    ExitCode::SUCCESS
  } else {
    ExitCode::FAILURE
  }
}
