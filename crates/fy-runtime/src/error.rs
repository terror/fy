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
  #[snafu(display("expected at least {}, found {actual}", Count::new(*expected, "argument")))]
  ArgumentsMinimum {
    actual: usize,
    backtrace: Option<Backtrace>,
    expected: usize,
  },
  #[snafu(display("`{name}` is already borrowed"))]
  Borrowed {
    backtrace: Option<Backtrace>,
    name: String,
  },
  #[snafu(display("the program doesn't match its recording"))]
  Diverged { backtrace: Option<Backtrace> },
  #[snafu(display("division by zero"))]
  DivisionByZero { backtrace: Option<Backtrace> },
  #[snafu(display("`{name}:` is given more than once"))]
  DuplicateLabel {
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
  #[snafu(display("a value belongs to a different VM"))]
  ForeignRoot { backtrace: Option<Backtrace> },
  #[snafu(display("{message}"))]
  Host {
    backtrace: Option<Backtrace>,
    message: String,
  },
  #[snafu(display(
    "`{name}` can't be assigned because a {kind} never changes, use `with` for a changed copy"
  ))]
  Immutable {
    backtrace: Option<Backtrace>,
    kind: Kind,
    name: String,
  },
  #[snafu(display("`{module}` imports itself"))]
  ImportCycle {
    backtrace: Option<Backtrace>,
    module: String,
  },
  #[snafu(display("{value} can't be converted to a float exactly"))]
  Inexact {
    backtrace: Option<Backtrace>,
    value: String,
  },
  #[snafu(display("failed to read input"))]
  Input {
    backtrace: Option<Backtrace>,
    source: io::Error,
  },
  #[snafu(display("integer {value} is out of range for `{target}`"))]
  IntegerRange {
    backtrace: Option<Backtrace>,
    target: &'static str,
    value: i128,
  },
  #[snafu(display("interrupted"))]
  Interrupted {
    backtrace: Option<Backtrace>,
    vm: u64,
  },
  #[snafu(display("`{text}` is not a number"))]
  InvalidNumber {
    backtrace: Option<Backtrace>,
    text: String,
  },
  #[snafu(display("missing key `{key}`"))]
  MissingKey {
    backtrace: Option<Backtrace>,
    key: String,
  },
  #[snafu(display("missing `{name}:`"))]
  MissingLabel {
    backtrace: Option<Backtrace>,
    name: String,
  },
  #[snafu(display("`{name}` has no fields, write it without parentheses"))]
  NoConstructor {
    backtrace: Option<Backtrace>,
    name: String,
  },
  #[snafu(display("{kind} has no field `{name}`"))]
  NoFields {
    backtrace: Option<Backtrace>,
    kind: Kind,
    name: String,
  },
  #[snafu(display("no pattern matches {value}"))]
  NoMatch {
    backtrace: Option<Backtrace>,
    value: String,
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
  #[snafu(display(
    "only a call to a function can be retried or returned from"
  ))]
  NotRestartable { backtrace: Option<Backtrace> },
  #[snafu(display("number is out of range"))]
  NumberRange { backtrace: Option<Backtrace> },
  #[snafu(display("out of fuel"))]
  OutOfFuel {
    backtrace: Option<Backtrace>,
    vm: u64,
  },
  #[snafu(display("out of memory"))]
  OutOfMemory {
    backtrace: Option<Backtrace>,
    vm: u64,
  },
  #[snafu(display("failed to write output"))]
  Output {
    backtrace: Option<Backtrace>,
    source: io::Error,
  },
  #[snafu(display("integer overflow"))]
  Overflow { backtrace: Option<Backtrace> },
  #[snafu(display("{}", diagnostic.as_ref().map_or_else(|| message.clone(), ToString::to_string)))]
  Raised {
    diagnostic: Option<Box<Diagnostic>>,
    message: String,
    value: Root,
  },
  #[snafu(display("failed to record"))]
  Record {
    backtrace: Option<Backtrace>,
    source: io::Error,
  },
  #[snafu(display("the recording ends here"))]
  RecordingEnd { backtrace: Option<Backtrace> },
  #[snafu(display("too much recursion"))]
  Recursion { backtrace: Option<Backtrace> },
  #[snafu(display(
    "slice from {start} to {end} is out of range for length {length}"
  ))]
  SliceRange {
    backtrace: Option<Backtrace>,
    end: i64,
    length: usize,
    start: i64,
  },
  #[snafu(display("only lists and maps can be spread, found {kind}"))]
  Spread {
    backtrace: Option<Backtrace>,
    kind: Kind,
  },
  #[snafu(display("maps can't be spread into lists"))]
  SpreadMap { backtrace: Option<Backtrace> },
  #[snafu(display("{}", diagnostics.iter().map(Diagnostic::to_string).collect::<Vec<String>>().join("\n")))]
  Syntax {
    backtrace: Option<Backtrace>,
    diagnostics: Vec<Diagnostic>,
  },
  #[snafu(display("Rust code can't run in a replay"))]
  Unavailable { backtrace: Option<Backtrace> },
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
  #[snafu(display("module `{module}` was not found"))]
  UndefinedModule {
    backtrace: Option<Backtrace>,
    module: String,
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
  #[snafu(display(
    "built-in and host functions take no labels, found `{name}:`"
  ))]
  UnexpectedLabel {
    backtrace: Option<Backtrace>,
    name: String,
  },
  #[snafu(display("`{function}` takes no `{name}:`"))]
  UnknownLabel {
    backtrace: Option<Backtrace>,
    function: String,
    name: String,
  },
  #[snafu(display("module `{module}` can't be read: {source}"))]
  UnreadableModule {
    backtrace: Option<Backtrace>,
    module: String,
    source: io::Error,
  },
  #[snafu(display("{what} can't be recorded"))]
  Unrecordable {
    backtrace: Option<Backtrace>,
    what: String,
  },
  #[snafu(display("type `{name}` is not registered"))]
  UnregisteredType {
    backtrace: Option<Backtrace>,
    name: String,
  },
  #[snafu(display("`{name}` is used before its definition"))]
  UsedEarly {
    backtrace: Option<Backtrace>,
    name: String,
  },
  #[snafu(display("`with` changes structs and maps, found {kind}"))]
  With {
    backtrace: Option<Backtrace>,
    kind: Kind,
  },
}

impl Error {
  pub fn diagnostics(&self) -> &[Diagnostic] {
    match self {
      Self::Raised {
        diagnostic: Some(diagnostic),
        ..
      } => slice::from_ref(diagnostic),
      Self::Syntax { diagnostics, .. } => diagnostics,
      _ => &[],
    }
  }

  pub(crate) fn is_fatal(&self) -> bool {
    matches!(
      self,
      Self::Diverged { .. }
        | Self::Interrupted { .. }
        | Self::OutOfFuel { .. }
        | Self::OutOfMemory { .. }
        | Self::Record { .. }
        | Self::RecordingEnd { .. }
        | Self::Unrecordable { .. }
    )
  }

  pub fn new(message: impl Display) -> Self {
    error::Host {
      message: message.to_string(),
    }
    .build()
  }

  pub fn undefined_module(module: &str) -> Self {
    error::UndefinedModule { module }.build()
  }

  pub fn unreadable_module(module: &str, source: io::Error) -> Self {
    error::UnreadableModule { module }.into_error(source)
  }
}
