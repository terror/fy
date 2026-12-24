use super::*;

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct Name {
  pub marks: Vec<Mark>,
  pub text: String,
}

impl Display for Name {
  fn fmt(&self, f: &mut Formatter) -> fmt::Result {
    write!(f, "{}", self.text)
  }
}

impl From<&str> for Name {
  fn from(text: &str) -> Self {
    text.to_string().into()
  }
}

impl From<String> for Name {
  fn from(text: String) -> Self {
    Self {
      marks: Vec::new(),
      text,
    }
  }
}

impl PartialEq<str> for Name {
  fn eq(&self, text: &str) -> bool {
    self.text == text
  }
}

impl Name {
  #[must_use]
  pub fn append(&self, suffix: &str) -> Self {
    let Self { marks, text } = self;

    Self {
      marks: marks.clone(),
      text: format!("{text}{suffix}"),
    }
  }

  #[must_use]
  pub fn mark(&self, mark: Mark) -> Self {
    let Self { marks, text } = self;

    Self {
      marks: marks.iter().copied().chain([mark]).collect(),
      text: text.clone(),
    }
  }

  pub fn unmark(&self) -> Option<(Mark, Self)> {
    let (mark, marks) = self.marks.split_last()?;

    Some((
      *mark,
      Self {
        marks: marks.to_vec(),
        text: self.text.clone(),
      },
    ))
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn marks() {
    let foo = Name::from("foo");

    let marked = foo.mark(Mark(1)).mark(Mark(2));

    assert_ne!(marked, foo);
    assert_eq!(marked.to_string(), "foo");
    assert_eq!(marked.unmark(), Some((Mark(2), foo.mark(Mark(1)))));
    assert_eq!(foo.unmark(), None);
  }
}
