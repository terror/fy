use super::*;

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct PackageName(String);

impl PackageName {
  pub(crate) fn from_address(address: &str) -> Result<Self, PackageNameError> {
    let name = address
      .trim_end_matches(['/', '\\'])
      .rsplit(['/', '\\', ':'])
      .next()
      .unwrap();

    let name = name.strip_suffix(".git").unwrap_or(name);

    name.strip_prefix("fy-").unwrap_or(name).parse()
  }

  pub(crate) fn owns(&self, path: &Utf8Path) -> bool {
    path.extension() == Some("fy")
      && (path.starts_with(&self.0) || path == format!("{self}.fy"))
  }
}

impl Display for PackageName {
  fn fmt(&self, f: &mut Formatter) -> fmt::Result {
    self.0.fmt(f)
  }
}

impl FromStr for PackageName {
  type Err = PackageNameError;

  fn from_str(s: &str) -> Result<Self, Self::Err> {
    let is_name = s.starts_with(|c: char| c.is_ascii_lowercase())
      && s
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');

    ensure! {
      is_name && !matches!(s, "fy" | "host"),
      package_name_error::PackageName { name: s },
    }

    Ok(Self(s.into()))
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn from_address() {
    #[track_caller]
    fn case(address: &str, expected: &str) {
      assert_eq!(
        PackageName::from_address(address).unwrap().to_string(),
        expected
      );
    }

    case("https://foo.com/bar/baz", "baz");
    case("https://foo.com/bar/fy-baz.git/", "baz");
    case("git@foo.com:baz-1.git", "baz-1");
    case(r"C:\foo\baz", "baz");
  }

  #[test]
  fn from_str_errors() {
    #[track_caller]
    fn case(s: &str) {
      assert_eq!(
        s.parse::<PackageName>().unwrap_err().to_string(),
        format!("`{s}` can't be the name of a package")
      );
    }

    case("");
    case("..");
    case("-foo");
    case("Foo");
    case("foo/bar");
    case("fy");
    case("host");
  }

  #[test]
  fn owns() {
    #[track_caller]
    fn case(path: &str, expected: bool) {
      assert_eq!(
        "foo".parse::<PackageName>().unwrap().owns(path.into()),
        expected
      );
    }

    case("foo.fy", true);
    case("foo/bar/baz.fy", true);
    case("foo/bar", false);
    case("foobar.fy", false);
    case("bar/foo.fy", false);
  }
}
