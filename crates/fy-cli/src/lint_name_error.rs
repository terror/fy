use super::*;

#[derive(Debug, PartialEq, Snafu)]
#[snafu(context(suffix(false)), visibility(pub(crate)))]
pub(crate) enum LintNameError {
  #[snafu(display("unknown lint `{lint}`, expected {expected}"))]
  Unknown { expected: String, lint: String },
}
