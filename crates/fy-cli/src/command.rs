use super::*;

#[derive(Debug, PartialEq)]
pub(crate) enum Command {
  Abort,
  Evaluate(String),
  Frame(usize),
  Help,
  Load(Utf8PathBuf),
  Quit,
  Retry(Option<usize>),
  Return(String),
  Stack,
}

impl Command {
  pub(crate) const HELP: &str = "\
:abort          let the error go
:frame <call>   look inside another call
:help           show this
:load <path>    run a file
:quit           leave
:retry [call]   make a call again, with the arguments it had
:return [code]  return a value from the call instead
:stack          show the calls and their variables";

  fn call(argument: &str) -> Result<usize> {
    argument
      .parse::<usize>()
      .ok()
      .context(error::CommandCall { argument })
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
      ("frame", argument) => Self::call(argument).map(Self::Frame),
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
    case(":frame 1", Command::Frame(1));
    case(":help", Command::Help);
    case(":load foo bar", Command::Load("foo bar".into()));
    case(":quit", Command::Quit);
    case(":retry", Command::Retry(None));
    case(":retry 1", Command::Retry(Some(1)));
    case(":return", Command::Return("nil".into()));
    case(":return (foo)", Command::Return("(foo)".into()));
    case(":stack", Command::Stack);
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
    case(":retry foo", "`foo` is not the number of a call");
  }
}
