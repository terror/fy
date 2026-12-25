use super::*;

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum Key {
  Integer(i64),
  String(String),
  Symbol(Name),
}

impl Key {
  #[must_use]
  pub fn normalize(&self) -> Self {
    match self {
      Self::Integer(_) | Self::String(_) => self.clone(),
      Self::Symbol(name) => Self::String(name.text.clone()),
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn normalize() {
    #[track_caller]
    fn case(key: Key, expected: Key) {
      assert_eq!(key.normalize(), expected);
    }

    case(Key::Integer(1), Key::Integer(1));
    case(Key::String("foo".into()), Key::String("foo".into()));
    case(
      Key::Symbol(Name::from("foo").mark(Mark(0))),
      Key::String("foo".into()),
    );
  }
}
