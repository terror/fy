use super::*;

#[wasm_bindgen]
pub struct Loan {
  vm: Vm,
  window: Window,
}

#[wasm_bindgen]
impl Loan {
  pub fn call(&mut self, lent: bool) -> Result<Ts<View>, JsError> {
    Ok(self.press(lent).into_ts()?)
  }

  pub fn load(&mut self, source: &str) -> Result<Ts<View>, JsError> {
    Ok(self.start(source).into_ts()?)
  }

  #[must_use]
  #[wasm_bindgen(constructor)]
  pub fn new() -> Self {
    let mut vm = Vm::new();

    vm.register(
      HostType::<Window>::new("Window")
        .field("count", |window| &mut window.count)
        .field("hue", |window| &mut window.hue)
        .field("title", |window| &mut window.title),
    )
    .unwrap();

    vm.memory(Some(MEMORY));
    vm.output(io::sink());

    Self {
      vm,
      window: Window {
        count: 0,
        hue: 40.0,
        title: "untitled".into(),
      },
    }
  }
}

impl Loan {
  const FUEL: u64 = 1_000_000;

  #[must_use]
  pub fn press(&mut self, lent: bool) -> View {
    self.vm.fuel(Some(Self::FUEL));

    let window = &mut self.window;

    let result = self.vm.scope(|scope| {
      if lent {
        scope.lend("window", window)?;
      }

      let press = scope.global("press")?;

      scope.call(press, &[]).map(|_| ())
    });

    self.view(result)
  }

  #[must_use]
  pub fn start(&mut self, source: &str) -> View {
    self.vm.fuel(Some(Self::FUEL));

    let result = self
      .vm
      .scope(|scope| scope.run("window", source).map(|_| ()));

    self.view(result)
  }

  fn view(&self, result: fy_runtime::Result) -> View {
    let Window { count, hue, title } = &self.window;

    View {
      count: *count,
      hue: *hue,
      problems: result.err().as_ref().map_or_default(Problem::from_error),
      title: title.clone(),
    }
  }
}

impl Default for Loan {
  fn default() -> Self {
    Self::new()
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn limits() {
    let mut loan = Loan::new();

    let view = loan.start(
      "(define (press)
        (let loop (x \"foo\" n 18)
          (if (= n 0)
            (print x)
            (loop \"{x}{x}\" (- n 1)))))",
    );

    assert_eq!(view.problems, []);
    assert_eq!(loan.press(false).problems, []);

    assert_eq!(
      loan
        .start("(let loop (x \"foo\") (loop \"{x}{x}\"))")
        .problems[0]
        .message,
      "out of memory"
    );
  }

  #[test]
  fn writes_reach_the_window_while_it_is_lent() {
    let mut loan = Loan::new();

    let view = loan.start(
      "(import host/window)
      (define (press)
        (update! window.count + 1)
        (set! window.title \"foo {window.count}\"))",
    );

    assert_eq!(view.problems, []);

    let view = loan.press(true);

    assert_eq!(view.problems, []);
    assert_eq!(view.title, "foo 1");

    assert_eq!(
      loan.press(false).problems[0].message,
      "`window` is not lent"
    );
  }
}
