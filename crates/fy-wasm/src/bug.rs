#[derive(Clone)]
pub(crate) struct Bug {
  pub(crate) angle: f64,
  pub(crate) charge: f64,
  pub(crate) glow: f64,
  pub(crate) home_x: f64,
  pub(crate) home_y: f64,
  pub(crate) id: i64,
  pub(crate) sees: i64,
  pub(crate) speed: f64,
  pub(crate) x: f64,
  pub(crate) y: f64,
}

impl Bug {
  pub(crate) fn distance(&self, x: f64, y: f64) -> f64 {
    (self.x - x).hypot(self.y - y)
  }

  pub(crate) fn toward(&mut self, x: f64, y: f64) {
    if self.distance(x, y) < 1.0 {
      self.x = x;
      self.y = y;
      self.speed = 0.0;
      return;
    }

    self.angle = (y - self.y).atan2(x - self.x);
  }
}
