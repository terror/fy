use super::*;

const FUEL: u64 = 100_000_000;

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

#[must_use]
#[wasm_bindgen]
pub fn format(source: &str) -> Option<String> {
  fy_syntax::format("playground", source).ok()
}

#[must_use]
pub fn run(source: &str, input: &str) -> Execution {
  let mut vm = Vm::new();

  let output = Output::default();

  vm.input(io::Cursor::new(input.to_owned()));

  vm.output(output.clone());

  vm.fuel(Some(FUEL));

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

#[wasm_bindgen(js_name = run)]
pub fn run_source(source: &str, input: &str) -> Result<Ts<Execution>, JsError> {
  Ok(run(source, input).into_ts()?)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn output_is_limited() {
    assert_eq!(
      run("(while true (print \"foo\"))", "").problems[0].message,
      "failed to write output"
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
