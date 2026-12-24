use super::*;

#[derive(Debug, Snafu)]
#[snafu(context(suffix(false)), visibility(pub(crate)))]
pub enum Error {
  #[snafu(display("expected {}, found {actual}", Count::new(*expected, "argument")))]
  Arguments {
    actual: usize,
    backtrace: Option<Backtrace>,
    expected: usize,
  },
  #[snafu(display("`{name}` is already defined"))]
  DuplicateName {
    backtrace: Option<Backtrace>,
    name: String,
  },
  #[snafu(display("list is empty"))]
  EmptyList { backtrace: Option<Backtrace> },
  #[snafu(display("{message}"))]
  Host {
    backtrace: Option<Backtrace>,
    message: String,
  },
  #[snafu(display("integer {value} is out of range for `{target}`"))]
  IntegerRange {
    backtrace: Option<Backtrace>,
    target: &'static str,
    value: i128,
  },
  #[snafu(display("`{name}` is not defined"))]
  UndefinedName {
    backtrace: Option<Backtrace>,
    name: String,
  },
  #[snafu(display("expected {expected}, found {actual}"))]
  UnexpectedKind {
    actual: Kind,
    backtrace: Option<Backtrace>,
    expected: Kind,
  },
}
