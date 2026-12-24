use super::*;

#[derive(Debug, Snafu)]
#[snafu(context(suffix(false)), visibility(pub(crate)))]
pub enum Error {
  #[snafu(display("list is empty"))]
  EmptyList { backtrace: Option<Backtrace> },
  #[snafu(display("integer {value} is out of range for `{target}`"))]
  IntegerRange {
    backtrace: Option<Backtrace>,
    target: &'static str,
    value: i128,
  },
  #[snafu(display("expected {expected}, found {actual}"))]
  UnexpectedKind {
    actual: Kind,
    backtrace: Option<Backtrace>,
    expected: Kind,
  },
}
