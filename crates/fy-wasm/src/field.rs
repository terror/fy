use super::*;

#[wasm_bindgen]
pub struct Field {
  awake: bool,
  bugs: Vec<Bug>,
  random: Rc<Cell<u64>>,
  time: f64,
  vm: Vm,
}

#[wasm_bindgen]
impl Field {
  pub fn load(&mut self, source: &str) -> Result<Ts<Execution>, JsError> {
    Ok(Self::execution(self.start(source)).into_ts()?)
  }

  #[must_use]
  #[wasm_bindgen(constructor)]
  pub fn new(count: i32, width: f64, seed: u32) -> Self {
    let random = Rc::new(Cell::new(u64::from(seed) | 1));

    let bugs = (0..count)
      .map(|id| Bug {
        angle: Self::next(&random) * TAU,
        charge: Self::next(&random),
        glow: 0.0,
        home_x: 0.0,
        home_y: 0.0,
        id: id.into(),
        sees: 0,
        speed: 6.0,
        x: Self::next(&random) * width,
        y: Self::next(&random) * Self::HEIGHT,
      })
      .collect();

    Self {
      awake: false,
      bugs,
      vm: Self::vm(&random),
      random,
      time: 0.0,
    }
  }

  pub fn send_home(&mut self, points: &[f64]) {
    for (bug, point) in self
      .bugs
      .iter_mut()
      .zip(points.as_chunks::<2>().0.iter().cycle())
    {
      bug.home_x = point[0];
      bug.home_y = point[1];
    }
  }

  #[must_use]
  pub fn snapshot(&self) -> Vec<f32> {
    self
      .bugs
      .iter()
      .flat_map(|bug| [bug.x, bug.y, bug.angle, bug.glow])
      .map(Self::narrow)
      .collect()
  }

  pub fn step(
    &mut self,
    elapsed: f64,
    width: f64,
    mouse_x: f64,
    mouse_y: f64,
  ) -> Result<Ts<Execution>, JsError> {
    Ok(
      Self::execution(self.advance(elapsed, width, (mouse_x, mouse_y)))
        .into_ts()?,
    )
  }
}

impl Field {
  const FUEL: u64 = 2_000_000;
  const HEIGHT: f64 = 100.0;
  const SIGHT: f64 = 60.0;

  pub fn advance(
    &mut self,
    elapsed: f64,
    width: f64,
    mouse: (f64, f64),
  ) -> Vec<Problem> {
    self.time += elapsed;

    let sees = self
      .bugs
      .iter()
      .map(|bug| {
        self
          .bugs
          .iter()
          .filter(|other| {
            other.id != bug.id
              && other.glow > 0.99
              && bug.distance(other.x, other.y) < Self::SIGHT
          })
          .count()
      })
      .collect::<Vec<usize>>();

    for (bug, sees) in self.bugs.iter_mut().zip(sees) {
      bug.glow = (bug.glow * (-elapsed * 3.0).exp()).max(0.0);
      bug.sees = sees.try_into().unwrap();
      bug.speed = 6.0;
      bug.angle += (Self::next(&self.random) - 0.5) * 6.0 * elapsed;
    }

    let result = if self.awake { self.fly(mouse) } else { Ok(()) };

    for bug in &mut self.bugs {
      let (sin, cos) = bug.angle.sin_cos();

      bug.x += cos * bug.speed.clamp(-80.0, 80.0) * elapsed;
      bug.y += sin * bug.speed.clamp(-80.0, 80.0) * elapsed;

      if bug.x < 0.0 && cos < 0.0 || bug.x > width && cos > 0.0 {
        bug.angle = TAU / 2.0 - bug.angle;
      }

      if bug.y < 0.0 && sin < 0.0 || bug.y > Self::HEIGHT && sin > 0.0 {
        bug.angle = -bug.angle;
      }

      if !(bug.x.is_finite() && bug.y.is_finite() && bug.angle.is_finite()) {
        bug.x = width / 2.0;
        bug.y = Self::HEIGHT / 2.0;
        bug.angle = 0.0;
      }

      bug.x = bug.x.clamp(-1.0, width + 1.0);
      bug.y = bug.y.clamp(-1.0, Self::HEIGHT + 1.0);
    }

    match result {
      Err(error) => {
        self.awake = false;
        Problem::from_error(&error)
      }
      Ok(()) => Vec::new(),
    }
  }

  fn execution(problems: Vec<Problem>) -> Execution {
    Execution {
      output: String::new(),
      problems,
      value: None,
    }
  }

  fn fly(&mut self, (mouse_x, mouse_y): (f64, f64)) -> fy_runtime::Result {
    self.vm.fuel(Some(Self::FUEL));

    let time = self.time;

    for bug in &mut self.bugs {
      self.vm.scope(|scope| {
        scope.lend("bug", bug)?;

        let fly = scope.global("fly")?;

        let arguments = [
          scope.value(time)?,
          scope.value(mouse_x)?,
          scope.value(mouse_y)?,
        ];

        scope.call(fly, &arguments).map(|_| ())
      })?;
    }

    Ok(())
  }

  #[expect(clippy::cast_possible_truncation)]
  fn narrow(value: f64) -> f32 {
    value as f32
  }

  fn next(random: &Cell<u64>) -> f64 {
    let mut state = random.get();

    state ^= state << 13;
    state ^= state >> 7;
    state ^= state << 17;

    random.set(state);

    let value = u32::try_from(state >> 32).unwrap();

    f64::from(value) / f64::from(u32::MAX)
  }

  pub fn start(&mut self, source: &str) -> Vec<Problem> {
    self.vm = Self::vm(&self.random);

    self.vm.fuel(Some(Self::FUEL));

    let result = self.vm.scope(|scope| {
      scope.run("fly", source)?;
      scope.global("fly").map(|_| ())
    });

    self.awake = result.is_ok();

    result.err().as_ref().map_or_default(Problem::from_error)
  }

  fn vm(random: &Rc<Cell<u64>>) -> Vm {
    let mut vm = Vm::new();

    vm.register(
      HostType::<Bug>::new("Bug")
        .field("angle", |bug| &mut bug.angle)
        .field("charge", |bug| &mut bug.charge)
        .field("glow", |bug| &mut bug.glow)
        .field("home-x", |bug| &mut bug.home_x)
        .field("home-y", |bug| &mut bug.home_y)
        .field("id", |bug| &mut bug.id)
        .field("sees", |bug| &mut bug.sees)
        .field("speed", |bug| &mut bug.speed)
        .field("x", |bug| &mut bug.x)
        .field("y", |bug| &mut bug.y)
        .method("flash", |bug: &mut Bug| bug.glow = 1.0)
        .method("toward", |bug: &mut Bug, x: f64, y: f64| bug.toward(x, y)),
    )
    .unwrap();

    vm.function("cos", f64::cos).unwrap();

    vm.function("sin", f64::sin).unwrap();

    vm.function("random", {
      let random = random.clone();
      move || Self::next(&random)
    })
    .unwrap();

    vm.output(Output::default());

    vm
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  const ELAPSED: f64 = 1.0 / 60.0;

  fn busiest(flashes: &[usize]) -> usize {
    flashes
      .windows(6)
      .map(|window| window.iter().sum())
      .max()
      .unwrap()
  }

  fn flashes(field: &mut Field, steps: usize) -> Vec<usize> {
    (0..steps)
      .map(|_| {
        assert_eq!(field.advance(ELAPSED, 160.0, (0.0, 0.0)), []);

        field.bugs.iter().filter(|bug| bug.glow > 0.99).count()
      })
      .collect()
  }

  #[test]
  fn errors_put_bugs_to_sleep() {
    let mut field = Field::new(3, 160.0, 1);

    assert_eq!(
      field.start("(import host/bug)\n(define (fly time x y) bug.foo)"),
      []
    );

    assert_eq!(
      field.advance(ELAPSED, 160.0, (0.0, 0.0))[0].message,
      "`Bug` has no field or method `foo`"
    );

    assert_eq!(field.advance(ELAPSED, 160.0, (0.0, 0.0)), []);
  }

  #[test]
  fn neighbors_fall_into_step() {
    let mut field = Field::new(60, 160.0, 7);

    assert_eq!(
      field.start(include_str!("../../../www/src/scripts/together.fy")),
      []
    );

    let before = busiest(&flashes(&mut field, 180));

    flashes(&mut field, 60 * 40);

    let after = busiest(&flashes(&mut field, 180));

    assert!(before < 30, "{before}");
    assert_eq!(after, 60);
  }

  #[test]
  fn scripts_fly() {
    for source in [
      include_str!("../../../www/src/scripts/follow.fy"),
      include_str!("../../../www/src/scripts/spell.fy"),
      include_str!("../../../www/src/scripts/wave.fy"),
    ] {
      let mut field = Field::new(3, 160.0, 1);

      field.send_home(&[80.0, 50.0]);

      assert_eq!(field.start(source), []);

      flashes(&mut field, 60);
    }
  }
}
