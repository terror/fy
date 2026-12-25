use super::*;

#[derive(Debug, PartialEq, Snafu)]
#[snafu(visibility(pub(crate)))]
pub enum CompileErrorKind {
  #[snafu(display("only structs can have capitalized names"))]
  Capitalized,
  #[snafu(display("`{name}` is already defined"))]
  Duplicate { name: String },
  #[snafu(display("this key is given more than once"))]
  DuplicateKey,
  #[snafu(display("`()` has nothing to call"))]
  EmptyForm,
  #[snafu(display(
    "`{name}` is lent by the host, import it with `(import host/{name})`"
  ))]
  HostValue { name: String },
  #[snafu(display("expected {usage}"))]
  MacroArguments { usage: String },
  #[snafu(display("code can't run in a macro yet"))]
  MacroCode,
  #[snafu(display("macros expand too deeply"))]
  MacroDepth,
  #[snafu(display("values repeated together must have the same length"))]
  MacroLength,
  #[snafu(display("only one `...` is allowed here"))]
  MacroRepeat,
  #[snafu(display("macros expand to too much code"))]
  MacroSize,
  #[snafu(display("`{name}` is a macro and can't be used as a value"))]
  MacroValue { name: String },
  #[snafu(display("`{name}` can match several values, follow it with `...`"))]
  MacroVariable { name: String },
  #[snafu(display("expected `{usage}`"))]
  Malformed { usage: &'static str },
  #[snafu(display("maps are written `{{key: value ...}}`"))]
  MapEntry,
  #[snafu(display("`{form}` can only be used at the top of a file or body"))]
  Misplaced { form: &'static str },
  #[snafu(display("`{name}` is a module and can't be used as a value"))]
  ModuleValue { name: String },
  #[snafu(display("code is nested too deeply"))]
  Nested,
  #[snafu(display("`{name}` can't be assigned"))]
  NotAssignable { name: String },
  #[snafu(display("lists and maps can't be called"))]
  NotCallable,
  #[snafu(display("`{module}` does not export `{name}`{suggestion}"))]
  NotExported {
    module: String,
    name: String,
    suggestion: Suggestion,
  },
  #[snafu(display("patterns inside `or` must bind the same names"))]
  OrNames,
  #[snafu(display("parameters go in order: names, `& rest`, then labels"))]
  ParameterOrder,
  #[snafu(display("this is not a pattern"))]
  Pattern,
  #[snafu(display("`{word}` can't be used as a name"))]
  Reserved { word: String },
  #[snafu(display("`&` must come last in a pattern"))]
  SpreadPosition,
  #[snafu(display(
    "`{name}` has {}, found {actual}",
    Count::new(*expected, "field")
  ))]
  StructArity {
    actual: usize,
    expected: usize,
    name: String,
  },
  #[snafu(display("struct names must be capitalized"))]
  StructName,
  #[snafu(display("match its fields with `({name} ...)`"))]
  StructPattern { name: String },
  #[snafu(display("`{form}` can only be used at the top of a file"))]
  TopLevel { form: &'static str },
  #[snafu(display("`{name}` is not defined{suggestion}"))]
  Undefined {
    name: String,
    suggestion: Suggestion,
  },
  #[snafu(display("`{name}` has no field `{field}`{suggestion}"))]
  UndefinedField {
    field: String,
    name: String,
    suggestion: Suggestion,
  },
  #[snafu(display("`{text}` can't be used here"))]
  Unexpected { text: &'static str },
  #[snafu(display("`{name}` is used before its definition"))]
  UsedEarly { name: String },
}
