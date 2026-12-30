use super::*;

#[derive(Debug, PartialEq, Snafu)]
#[snafu(context(suffix(false)), visibility(pub(crate)))]
#[snafu(display("`{name}` can't be the name of a package"))]
pub(crate) struct PackageNameError {
  name: String,
}
