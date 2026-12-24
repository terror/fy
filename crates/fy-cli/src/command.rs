use super::*;

#[derive(Debug, PartialEq)]
pub(crate) enum Command {
  Abort,
  Back(u64),
  Evaluate(String),
  Frame(usize),
  Goto(u64),
  Help,
  Load(Utf8PathBuf),
  Quit,
  Retry(Option<usize>),
  Return(String),
  Stack,
  Step(u64),
}

impl Command {
  pub(crate) const HELP: &str = "\
:abort          let the error go
:back [steps]   go back in a recording
:frame <call>   look inside another call
:goto <step>    go to a step of a recording
:help           show this
:load <path>    run a file
:quit           leave
:retry [call]   make a call again, with the arguments it had
:return [code]  return a value from the call instead
:stack          show the calls and their variables
:step [steps]   go forward in a recording";

  fn call(argument: &str) -> Result<usize> {
    argument
      .parse::<usize>()
      .ok()
      .context(error::CommandCall { argument })
  }

  fn steps(argument: &str) -> Result<u64> {
    argument
      .parse::<u64>()
      .ok()
      .context(error::CommandSteps { argument })
  }
}

impl FromStr for Command {
  type Err = Error;

  fn from_str(s: &str) -> Result<Self> {
    let s = s.trim();

    let Some(command) = s.strip_prefix(':') else {
      return Ok(Self::Evaluate(s.into()));
    };

    let (name, argument) = command
      .split_once(char::is_whitespace)
      .map_or((command, ""), |(name, argument)| (name, argument.trim()));

    match (name, argument) {
      ("abort", "") => Ok(Self::Abort),
      ("back", "") => Ok(Self::Back(1)),
      ("back", argument) => Self::steps(argument).map(Self::Back),
      ("frame", argument) => Self::call(argument).map(Self::Frame),
      ("goto", argument) => Self::steps(argument).map(Self::Goto),
      ("help", "") => Ok(Self::Help),
      ("load", path) if !path.is_empty() => Ok(Self::Load(path.into())),
      ("quit", "") => Ok(Self::Quit),
      ("retry", "") => Ok(Self::Retry(None)),
      ("retry", argument) => {
        Self::call(argument).map(|call| Self::Retry(Some(call)))
      }
      ("return", "") => Ok(Self::Return("nil".into())),
      ("return", source) => Ok(Self::Return(source.into())),
      ("stack", "") => Ok(Self::Stack),
      ("step", "") => Ok(Self::Step(1)),
      ("step", argument) => Self::steps(argument).map(Self::Step),
      _ => Err(error::Command { command: s }.build()),
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn from_str() {
    #[track_caller]
    fn case(s: &str, expected: Command) {
      assert_eq!(s.parse::<Command>().unwrap(), expected);
    }

    case(" foo ", Command::Evaluate("foo".into()));
    case(":abort", Command::Abort);
    case(":back", Command::Back(1));
    case(":back 2", Command::Back(2));
    case(":frame 1", Command::Frame(1));
    case(":goto 2", Command::Goto(2));
    case(":help", Command::Help);
    case(":load foo bar", Command::Load("foo bar".into()));
    case(":quit", Command::Quit);
    case(":retry", Command::Retry(None));
    case(":retry 1", Command::Retry(Some(1)));
    case(":return", Command::Return("nil".into()));
    case(":return (foo)", Command::Return("(foo)".into()));
    case(":stack", Command::Stack);
    case(":step", Command::Step(1));
    case(":step 2", Command::Step(2));
  }

  #[test]
  fn from_str_errors() {
    #[track_caller]
    fn case(s: &str, expected: &str) {
      assert_eq!(s.parse::<Command>().unwrap_err().to_string(), expected);
    }

    case(":foo", "unknown command `:foo`, try `:help`");
    case(":load", "unknown command `:load`, try `:help`");
    case(":frame foo", "`foo` is not the number of a call");
    case(":back foo", "`foo` is not a number of steps");
    case(":retry foo", "`foo` is not the number of a call");
  }
}
