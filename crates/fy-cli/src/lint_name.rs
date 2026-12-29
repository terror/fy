use super::*;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LintName(pub(crate) String);

impl FromStr for LintName {
  type Err = LintNameError;

  fn from_str(s: &str) -> Result<Self, Self::Err> {
    if s != "all" && !lints().any(|name| name == s) {
      let expected = iter::once("all")
        .chain(lints())
        .map(|name| format!("`{name}`"))
        .collect::<Vec<String>>()
        .join(", ");

      return Err(LintNameError::Unknown {
        expected,
        lint: s.into(),
      });
    }

    Ok(Self(s.into()))
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn from_str() {
    #[track_caller]
    fn case(s: &str, expected: &str) {
      assert_eq!(s.parse::<LintName>().unwrap().0, expected);
    }

    case("all", "all");
    case("hidden-builtin", "hidden-builtin");
    case("unused-variable", "unused-variable");
  }

  #[test]
  fn from_str_errors() {
    let error = "foo".parse::<LintName>().unwrap_err();

    assert_eq!(
      error,
      LintNameError::Unknown {
        expected:
          "`all`, `hidden-builtin`, `hidden-module`, `unreachable-code`, \
          `unused-import`, `unused-variable`"
            .into(),
        lint: "foo".into(),
      }
    );
    assert_eq!(
      error.to_string(),
      "unknown lint `foo`, expected `all`, `hidden-builtin`, \
        `hidden-module`, `unreachable-code`, `unused-import`, `unused-variable`"
    );
  }
}
