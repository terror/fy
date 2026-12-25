use super::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Expansion {
  pub depth: usize,
  pub name: String,
  pub outer: Option<Rc<Self>>,
}

impl Expansion {
  pub(crate) fn new(name: &str, outer: Option<Rc<Self>>) -> Rc<Self> {
    Rc::new(Self {
      depth: outer.as_ref().map_or(1, |outer| outer.depth + 1),
      name: name.into(),
      outer,
    })
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn new() {
    let foo = Expansion::new("foo", None);

    assert_eq!(
      *Expansion::new("bar", Some(foo.clone())),
      Expansion {
        depth: 2,
        name: "bar".into(),
        outer: Some(foo),
      }
    );
  }
}
