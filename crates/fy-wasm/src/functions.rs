use super::*;

const FUEL: u64 = 100_000_000;

pub(crate) const MEMORY: usize = 1 << 28;

#[must_use]
pub fn check(source: &str) -> Vec<Problem> {
  match fy_syntax::parse("playground", source) {
    Err(diagnostics) => diagnostics.iter().map(Problem::new).collect(),
    Ok(_) => Vec::new(),
  }
}

#[wasm_bindgen(js_name = check)]
pub fn check_source(source: &str) -> Result<Ts<Execution>, JsError> {
  Ok(
    Execution {
      output: String::new(),
      problems: check(source),
      value: None,
    }
    .into_ts()?,
  )
}

fn execute(
  source: &str,
  input: &str,
  fuel: Option<u64>,
  sleep: impl Fn(&str, Duration) -> Result<(), String> + 'static,
) -> Execution {
  let mut vm = Vm::new();

  let output = Output::default();

  vm.fuel(fuel);

  vm.memory(Some(MEMORY));

  vm.input(io::Cursor::new(input.to_owned()));

  vm.output(output.clone());

  for package in fy_std::contained() {
    vm.package(package);
  }

  let screen = output.clone();

  vm.function("clear", move || screen.clear()).unwrap();

  let screen = output.clone();

  vm.function("sleep", move |seconds: f64| {
    let duration = Duration::try_from_secs_f64(seconds)
      .map_err(|error| error.to_string())?;

    sleep(&screen.text(), duration)
  })
  .unwrap();

  let result = vm.scope(|scope| {
    scope
      .run("playground", source)
      .map(|value| scope.display(value))
  });

  let output = output.text();

  match result {
    Err(error) => Execution {
      output,
      problems: Problem::from_error(&error),
      value: None,
    },
    Ok(value) => Execution {
      output,
      problems: Vec::new(),
      value: (value != "nil").then_some(value),
    },
  }
}

#[must_use]
#[wasm_bindgen]
pub fn format(source: &str) -> Option<String> {
  fy_syntax::format("playground", source).ok()
}

#[must_use]
pub fn run(source: &str, input: &str) -> Execution {
  execute(source, input, Some(FUEL), |_, _| Ok(()))
}

#[wasm_bindgen(js_name = run)]
pub fn run_source(source: &str, input: &str) -> Result<Ts<Execution>, JsError> {
  Ok(run(source, input).into_ts()?)
}

#[wasm_bindgen]
pub fn stream(
  source: &str,
  input: &str,
  sleep: Function,
) -> Result<Ts<Execution>, JsError> {
  let execution = execute(source, input, None, move |output, duration| {
    sleep
      .call2(
        &JsValue::NULL,
        &output.into(),
        &duration.as_secs_f64().into(),
      )
      .map(|_| ())
      .map_err(|_| "failed to sleep".into())
  });

  Ok(execution.into_ts()?)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn game_of_life_runs_forever() {
    let execution = execute(
      include_str!("../../../examples/game-of-life.fy"),
      "",
      Some(100_000),
      |_, _| Ok(()),
    );

    assert_eq!(execution.problems[0].message, "out of fuel");
  }

  #[test]
  fn output_is_limited() {
    assert_eq!(
      run("(while true (print \"foo\"))", "").problems[0].message,
      "failed to write output"
    );
  }

  #[test]
  fn sleep_can_fail() {
    assert_eq!(
      execute("(sleep 1)", "", None, |_, _| Err("foo".into())).problems[0]
        .message,
      "foo"
    );
  }

  #[test]
  fn sleep_shows_output_since_clear() {
    let screens = Rc::new(RefCell::new(Vec::new()));

    let recorder = screens.clone();

    let execution = execute(
      "(print \"foo\") (clear) (print \"bar\") (sleep 1) (print \"baz\")",
      "",
      None,
      move |output, duration| {
        recorder.borrow_mut().push((output.to_owned(), duration));
        Ok(())
      },
    );

    assert_eq!(execution.output, "bar\nbaz\n");

    assert_eq!(
      *screens.borrow(),
      [("bar\n".to_owned(), Duration::from_secs(1))]
    );
  }

  #[test]
  fn website_scripts_run() {
    for source in [
      include_str!("../../../www/src/scripts/loan.fy"),
      include_str!("../../../www/src/scripts/marks.fy"),
      include_str!("../../../www/src/scripts/shapes.fy"),
    ] {
      assert_eq!(run(source, "").problems, []);
      assert_eq!(format(source).unwrap(), source);
    }
  }

  #[test]
  fn runs() {
    assert_eq!(
      run("(print (read-line)) (+ 1 2)", "foo"),
      Execution {
        output: "foo\n".into(),
        problems: Vec::new(),
        value: Some("3".into()),
      }
    );
  }
}
