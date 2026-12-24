use super::*;

#[derive(Clone, Debug, PartialEq, Snafu)]
#[snafu(visibility(pub(crate)))]
pub(crate) enum SyntaxErrorKind {
  #[snafu(display("expected a space before `{character}`"))]
  Adjacent { character: char },
  #[snafu(display("line is indented less than the closing `\"\"\"`"))]
  BlockIndentation,
  #[snafu(display("`\"\"\"` must be on a line of its own"))]
  BlockLayout,
  #[snafu(display("calls are written `({name} ...)`"))]
  Call { name: String },
  #[snafu(display("holes hold a single value"))]
  CrowdedHole,
  #[snafu(display("hole is empty, write `\\{{` for a literal brace"))]
  EmptyHole,
  #[snafu(display("integer is out of range"))]
  IntegerRange,
  #[snafu(display("unknown escape `\\{character}`"))]
  InvalidEscape { character: char },
  #[snafu(display("invalid number `{text}`"))]
  InvalidNumber { text: String },
  #[snafu(display("invalid name `{text}`"))]
  InvalidWord { text: String },
  #[snafu(display("labels can't contain holes"))]
  LabelHole,
  #[snafu(display(
    "hole contains only a literal, write `\\{{` for a literal brace"
  ))]
  LiteralHole,
  #[snafu(display("`=>` must be between a pattern and a result in `( )`"))]
  MisplacedArrow,
  #[snafu(display("`...` must follow something to repeat"))]
  MisplacedEllipsis,
  #[snafu(display("`&` must come before a name or value inside brackets"))]
  MisplacedSpread,
  #[snafu(display("expected a name after `.`"))]
  MissingField,
  #[snafu(display("maps hold `key: value` entries"))]
  MissingKey,
  #[snafu(display("expected a value after `{text}`"))]
  MissingValue { text: &'static str },
  #[snafu(display("brackets are nested too deeply"))]
  Nesting,
  #[snafu(display("`{character}` is never closed"))]
  Unclosed { character: char },
  #[snafu(display("string is never closed"))]
  UnclosedString,
  #[snafu(display("unexpected `{character}`"))]
  UnexpectedCharacter { character: char },
  #[snafu(display("labels can't be used here"))]
  UnexpectedLabel,
}
