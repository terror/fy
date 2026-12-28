use {
  mlua::Lua,
  rhai::Engine as Rhai,
  std::{
    env, fs,
    hint::black_box,
    time::{Duration, Instant},
  },
  steel::steel_vm::engine::Engine as Steel,
};

const BUDGET: Duration = Duration::from_millis(500);

const PROGRAMS: [&str; 10] = [
  "fib",
  "loop",
  "mandelbrot",
  "closures",
  "queens",
  "lists",
  "sort",
  "maps",
  "words",
  "trees",
];

fn measure<T>(mut run: impl FnMut() -> T) -> Duration {
  let start = Instant::now();

  let mut best = Duration::MAX;

  let mut runs = 0;

  while runs < 5 || start.elapsed() < BUDGET {
    let start = Instant::now();
    black_box(run());
    best = best.min(start.elapsed());
    runs += 1;
  }

  best
}

fn fy(source: &str) -> (Duration, String) {
  let mut vm = fy_runtime::Vm::new();

  let mut output = String::new();

  let duration = measure(|| {
    vm.scope(|scope| {
      let value = scope.run("bench", source).unwrap();
      output = scope.display(value);
    });
  });

  (duration, output)
}

fn lua(source: &str) -> (Duration, String) {
  let lua = Lua::new();

  let mut output = 0;

  let duration = measure(|| output = lua.load(source).eval::<i64>().unwrap());

  (duration, output.to_string())
}

fn rhai(source: &str) -> (Duration, String) {
  let mut engine = Rhai::new();

  engine.set_max_expr_depths(0, 0);

  let mut output = 0;

  let duration = measure(|| output = engine.eval::<i64>(source).unwrap());

  (duration, output.to_string())
}

fn steel(source: &str) -> (Duration, String) {
  let mut engine = Steel::new();

  let mut output = String::new();

  let duration = measure(|| {
    let values = engine
      .compile_and_run_raw_program(source.to_string())
      .unwrap();

    output = values.last().unwrap().to_string();
  });

  (duration, output)
}

fn main() {
  let filter = env::args().nth(1).unwrap_or_default();

  let engines = [
    ("fy", "fy", fy as fn(&str) -> (Duration, String)),
    ("steel", "scm", steel),
    ("rhai", "rhai", rhai),
    ("lua", "lua", lua),
  ];

  println!("| program | fy | Steel | Rhai | Lua 5.4 |");
  println!("| --- | ---: | ---: | ---: | ---: |");

  for program in PROGRAMS {
    if !program.contains(&filter) {
      continue;
    }

    let results = engines.map(|(_, extension, run)| {
      run(
        &fs::read_to_string(format!(
          "{}/programs/{program}.{extension}",
          env!("CARGO_MANIFEST_DIR"),
        ))
        .unwrap(),
      )
    });

    for ((name, _, _), (_, output)) in engines.iter().zip(&results) {
      assert_eq!(output, &results[0].1, "{name} disagrees on {program}");
    }

    let row = results
      .iter()
      .map(|(duration, _)| format!("{:.2} ms", duration.as_secs_f64() * 1e3))
      .collect::<Vec<String>>()
      .join(" | ");

    println!("| {program} | {row} |");
  }

  if filter.is_empty() {
    let row = [
      measure(|| {
        fy_runtime::Vm::new().scope(|scope| {
          scope.run("bench", "1").unwrap();
        });
      }),
      measure(|| {
        Steel::new()
          .compile_and_run_raw_program("1".to_string())
          .unwrap()
      }),
      measure(|| Rhai::new().eval::<i64>("1").unwrap()),
      measure(|| Lua::new().load("return 1").eval::<i64>().unwrap()),
    ]
    .iter()
    .map(|duration| format!("{:.2} ms", duration.as_secs_f64() * 1e3))
    .collect::<Vec<String>>()
    .join(" | ");

    println!("| start and run `1` | {row} |");
  }
}
