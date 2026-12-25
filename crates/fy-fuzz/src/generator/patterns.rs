use super::*;

impl Generator<'_, '_> {
  pub(super) fn arm(&mut self, of: Kind, kind: Kind, depth: usize) -> String {
    let mut names = Vec::new();

    let pattern = self.pattern(of, 2, &mut names);

    self.scoped(names, |this| {
      let pattern = if this.choose(4) == 3 {
        let guard = this.expression(Kind::Boolean, depth);
        format!("(when {pattern} {guard})")
      } else {
        pattern
      };

      format!("{pattern} => {}", this.expression(kind, depth))
    })
  }

  pub(super) fn matching(&mut self, kind: Kind, depth: usize) -> String {
    let of = self.kind();

    let value = self.expression(of, depth);

    let count = self.choose(3) + 1;

    let arms = self.join(count, |this| this.arm(of, kind, depth));

    let otherwise = if self.choose(8) == 7 {
      String::new()
    } else {
      format!(" _ => {}", self.expression(kind, depth))
    };

    format!("(match {value} {arms}{otherwise})")
  }

  pub(super) fn pattern(
    &mut self,
    kind: Kind,
    depth: usize,
    names: &mut Vec<(String, Kind)>,
  ) -> String {
    if depth == 0 || self.choose(4) == 0 {
      if self.choose(6) == 5 {
        return "_".into();
      }

      let name = self.name();

      names.push((name.clone(), kind));

      return name;
    }

    let depth = depth - 1;

    match kind {
      Kind::Boolean => self.pick(&["true", "false", "(or false true)"]).into(),
      Kind::Function => self.pattern(kind, 0, names),
      Kind::Integer => self
        .pick(&["0", "1", "(or 0 1)", "(or 1.0 2 3)", "-7", "0.5", "nil"])
        .into(),
      Kind::List => match self.choose(5) {
        0 => "[]".into(),
        1 => {
          let first = self.pattern(Kind::Integer, depth, names);
          let rest = self.pattern(Kind::List, depth, names);
          format!("[{first} & {rest}]")
        }
        2 => {
          let first = self.pattern(Kind::Integer, depth, names);
          let second = self.pattern(Kind::Integer, depth, names);
          format!("[{first} {second}]")
        }
        3 => {
          let first = self.pattern(Kind::Integer, depth, names);
          let second = self.pattern(Kind::Integer, depth, names);
          let rest = self.pattern(Kind::List, depth, names);
          format!("[{first} {second} & {rest}]")
        }
        _ => format!("[{}]", self.pattern(Kind::Integer, depth, names)),
      },
      Kind::Map => {
        let first = self.pattern(Kind::Integer, depth, names);

        if self.choose(2) == 0 {
          format!("{{{}: {first}}}", self.key())
        } else {
          let second = self.pattern(Kind::Integer, depth, names);
          format!("{{b: {first} a: {second}}}")
        }
      }
      Kind::Point => {
        let x = self.pattern(Kind::Integer, depth, names);

        if self.choose(2) == 0 {
          format!("(Point {x})")
        } else {
          let y = self.pattern(Kind::Integer, depth, names);
          format!("(Point {x} y: {y})")
        }
      }
      Kind::String => self
        .pick(&[r#""""#, r#""foo""#, r#"(or "ō" "foo")"#])
        .into(),
    }
  }
}
