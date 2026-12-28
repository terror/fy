use super::*;

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Call {
  pub function: String,
  pub name: String,
  pub position: (usize, usize),
  pub restartable: bool,
  pub text: String,
  pub variables: Vec<(String, String)>,
}

impl Call {
  pub(crate) fn new(scope: &Scope, call: &fy_runtime::Call) -> Self {
    Self {
      function: call.function.clone(),
      name: call.name.clone(),
      position: call.position,
      restartable: call.restartable,
      text: call.text.clone(),
      variables: scope
        .variables(call)
        .into_iter()
        .map(|variable| (variable.name, variable.value))
        .collect(),
    }
  }
}

impl Display for Call {
  fn fmt(&self, f: &mut Formatter) -> fmt::Result {
    let Self {
      function,
      name,
      position: (line, column),
      restartable,
      ..
    } = self;

    match (function.as_str(), restartable) {
      ("", false) => write!(f, "top level")?,
      ("", true) => write!(f, "a function")?,
      (function, _) => write!(f, "`{function}`")?,
    }

    write!(f, " at {name}:{line}:{column}")
  }
}

#[cfg(test)]
mod tests {
  use {super::*, pretty_assertions::assert_eq};

  #[test]
  fn display() {
    #[track_caller]
    fn case(function: &str, restartable: bool, expected: &str) {
      assert_eq!(
        Call {
          function: function.into(),
          name: "foo".into(),
          position: (1, 2),
          restartable,
          text: String::new(),
          variables: Vec::new(),
        }
        .to_string(),
        expected
      );
    }

    case("bar", true, "`bar` at foo:1:2");
    case("", true, "a function at foo:1:2");
    case("", false, "top level at foo:1:2");
  }
}
