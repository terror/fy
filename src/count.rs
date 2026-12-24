use super::*;

pub(crate) struct Count {
  count: usize,
  noun: &'static str,
}

impl Count {
  pub(crate) fn new(count: usize, noun: &'static str) -> Self {
    Self { count, noun }
  }
}

impl Display for Count {
  fn fmt(&self, f: &mut Formatter) -> fmt::Result {
    let Self { count, noun } = self;

    write!(f, "{count} {noun}{}", if *count == 1 { "" } else { "s" })
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn display() {
    #[track_caller]
    fn case(count: usize, expected: &str) {
      assert_eq!(Count::new(count, "foo").to_string(), expected);
    }

    case(0, "0 foos");
    case(1, "1 foo");
    case(2, "2 foos");
  }
}
