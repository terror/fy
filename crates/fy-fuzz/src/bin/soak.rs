use {
  fy_fuzz::{Check, Failure},
  std::{
    collections::BTreeMap,
    env,
    process::ExitCode,
    sync::{
      Mutex,
      atomic::{AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
  },
};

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

  let failures = Mutex::new(BTreeMap::<String, u64>::new());

  let next = AtomicU64::new(first);

  Failure::listen();

  thread::scope(|scope| {
    for _ in 0..thread::available_parallelism().unwrap().get() {
      let work = || {
        while Instant::now() < deadline {
          let seed = next.fetch_add(1, Ordering::Relaxed);

          let source = fy_fuzz::generate(&input(seed));

          for check in Check::ALL {
            let Some(failure) = Failure::find(check, &source) else {
              continue;
            };

            let key = format!("{check:?} at {}", failure.location);

            let count = {
              let mut failures = failures.lock().unwrap();
              let count = failures.entry(key.clone()).or_default();
              *count += 1;
              *count
            };

            if count == 1 {
              let source = failure.shrink(check, source.clone());

              let Failure { message, .. } =
                Failure::find(check, &source).unwrap_or(failure);

              println!("{key} with seed {seed}\n{message}\n{source}\n");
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

  let failures = failures.into_inner().unwrap();

  for (key, count) in &failures {
    println!("{key}: {count}");
  }

  println!(
    "checked {} programs, {} failures",
    next.into_inner() - first,
    failures.values().sum::<u64>()
  );

  if failures.is_empty() {
    ExitCode::SUCCESS
  } else {
    ExitCode::FAILURE
  }
}
