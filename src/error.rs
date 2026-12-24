use super::*;

#[derive(Debug, Snafu)]
#[snafu(context(suffix(false)), visibility(pub(crate)))]
pub enum Error {
  #[snafu(display("`{name}` is already lent"))]
  AlreadyLent {
    backtrace: Option<Backtrace>,
    name: String,
  },
  #[snafu(display("expected {}, found {actual}", Count::new(*expected, "argument")))]
  Arguments {
    actual: usize,
    backtrace: Option<Backtrace>,
    expected: usize,
  },
  #[snafu(display("`{name}` is already borrowed"))]
  Borrowed {
    backtrace: Option<Backtrace>,
    name: String,
  },
  #[snafu(display("`{class}` has more than one member named `{name}`"))]
  DuplicateMember {
    backtrace: Option<Backtrace>,
    class: String,
    name: String,
  },
  #[snafu(display("`{name}` is already defined"))]
  DuplicateName {
    backtrace: Option<Backtrace>,
    name: String,
  },
  #[snafu(display("`{name}` is already registered"))]
  DuplicateType {
    backtrace: Option<Backtrace>,
    name: String,
  },
  #[snafu(display("list is empty"))]
  EmptyList { backtrace: Option<Backtrace> },
  #[snafu(display("failed to read `{path}`"))]
  FilesystemRead {
    backtrace: Option<Backtrace>,
    path: String,
    source: io::Error,
  },
  #[snafu(display("failed to write `{path}`"))]
  FilesystemWrite {
    backtrace: Option<Backtrace>,
    path: String,
    source: io::Error,
  },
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
  #[snafu(display("`{name}` of `{class}` can't be assigned"))]
  NotAssignable {
    backtrace: Option<Backtrace>,
    class: String,
    name: String,
  },
  #[snafu(display("`{name}` is not lent"))]
  NotLent {
    backtrace: Option<Backtrace>,
    name: String,
  },
  #[cfg(feature = "cli")]
  #[snafu(display("language server failed"))]
  Server {
    backtrace: Option<Backtrace>,
    source: Box<dyn std::error::Error + Send + Sync>,
  },
  #[snafu(display("{}", diagnostics.iter().map(Diagnostic::to_string).collect::<Vec<String>>().join("\n")))]
  Syntax {
    backtrace: Option<Backtrace>,
    diagnostics: Vec<Diagnostic>,
  },
  #[snafu(display("`{name}` is a method of `{class}` and must be called"))]
  UncalledMethod {
    backtrace: Option<Backtrace>,
    class: String,
    name: String,
  },
  #[snafu(display("`{class}` has no field or method `{name}`"))]
  UndefinedMember {
    backtrace: Option<Backtrace>,
    class: String,
    name: String,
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
  #[snafu(display("`{path}` is not formatted"))]
  Unformatted {
    backtrace: Option<Backtrace>,
    path: String,
  },
  #[snafu(display("type `{name}` is not registered"))]
  UnregisteredType {
    backtrace: Option<Backtrace>,
    name: String,
  },
}
