use super::*;

pub(crate) struct Printer<'a> {
  comments: VecDeque<Span>,
  output: String,
  source: &'a str,
  width: usize,
}

impl<'a> Printer<'a> {
  const WIDTH: usize = 80;

  fn bindings(items: &[Datum]) -> Option<usize> {
    let [first, second, ..] = items else {
      return None;
    };

    if !first.is_keyword("let") {
      return None;
    }

    match second.kind {
      DatumKind::Form(_) => Some(1),
      DatumKind::Symbol(_) => Some(2),
      _ => None,
    }
  }

  fn column(&self) -> usize {
    let line = self.output.rfind('\n').map_or(0, |index| index + 1);

    self.output[line..].chars().count()
  }

  fn datum(&mut self, datum: &Datum) {
    let Datum { kind, span } = datum;

    match kind {
      DatumKind::Accessor(_)
      | DatumKind::Boolean(_)
      | DatumKind::Ellipsis
      | DatumKind::Float(_)
      | DatumKind::Integer(_)
      | DatumKind::Nil
      | DatumKind::String(_)
      | DatumKind::Symbol(_) => {
        self.output.push_str(span.text(self.source));

        while self
          .comments
          .pop_front_if(|comment| comment.start < span.end)
          .is_some()
        {}
      }
      DatumKind::Arm { pattern, result } => {
        let indent = self.column() + 2;

        let forced = self.overflows(datum);

        self.datum(pattern);

        self.output.push_str(" =>");

        self.separate(
          pattern.span.end,
          result.span.start,
          indent,
          Position::Middle { forced },
        );

        self.datum(result);
      }
      DatumKind::Form(items) => {
        let stride = self.overflows(datum).then_some(1);

        let indent = self.column() + 2;

        self.sequence(Bracket::Round, items, *span, indent, stride);
      }
      DatumKind::List(items) => {
        let stride = self.overflows(datum).then_some(1);

        let indent = self.column() + 1;

        self.sequence(Bracket::Square, items, *span, indent, stride);
      }
      DatumKind::Map(items) => {
        let stride = self.overflows(datum).then_some(1);

        let indent = self.column() + 1;

        self.sequence(Bracket::Curly, items, *span, indent, stride);
      }
      DatumKind::Pair { label, value, .. } => {
        let indent = self.column() + 2;

        self.output.push_str(label.text(self.source));

        if let Some(value) = value {
          self.separate(
            label.end,
            value.span.start,
            indent,
            Position::Middle { forced: false },
          );

          self.datum(value);
        }
      }
      DatumKind::Path { fields, object } => {
        self.datum(object);

        for field in fields {
          self.output.push('.');
          self.output.push_str(field);
        }
      }
      DatumKind::Prefixed { datum, prefix } => {
        self.output.push_str(prefix.text());
        self.datum(datum);
      }
      DatumKind::Spread(datum) => {
        let indent = self.column() + 2;

        self.output.push('&');

        self.separate(
          span.start + 1,
          datum.span.start,
          indent,
          Position::Middle { forced: false },
        );

        self.datum(datum);
      }
    }
  }

  fn lines(text: &str) -> usize {
    text.replace("\r\n", "\n").matches(['\n', '\r']).count()
  }

  pub(crate) fn new(source: &'a str) -> Self {
    Self {
      comments: VecDeque::new(),
      output: String::new(),
      source,
      width: Self::WIDTH,
    }
  }

  fn newline(&mut self, indent: usize, blank: bool) {
    self.output.push_str(if blank { "\n\n" } else { "\n" });
    self.output.extend(iter::repeat_n(' ', indent));
  }

  fn overflows(&self, datum: &Datum) -> bool {
    if self.width == usize::MAX {
      return false;
    }

    let mut printer = Self {
      comments: self
        .comments
        .iter()
        .copied()
        .take_while(|comment| comment.start < datum.span.end)
        .collect(),
      output: String::new(),
      source: self.source,
      width: usize::MAX,
    };

    printer.datum(datum);

    !printer.output.contains('\n')
      && self.column() + printer.output.chars().count() > self.width
  }

  pub(crate) fn print(mut self, module: Module) -> String {
    let Module {
      comments,
      data,
      discards: _,
    } = module;

    self.comments = comments.into();

    let mut previous = None;

    for datum in &data {
      let position = if previous.is_none() {
        Position::First
      } else {
        Position::Middle { forced: true }
      };

      self.separate(previous.unwrap_or(0), datum.span.start, 0, position);

      self.datum(datum);

      previous = Some(datum.span.end);
    }

    self.separate(previous.unwrap_or(0), self.source.len(), 0, Position::Last);

    let output = self.output.trim_end();

    if output.is_empty() {
      String::new()
    } else {
      format!("{output}\n")
    }
  }

  fn separate(
    &mut self,
    mut previous: usize,
    next: usize,
    indent: usize,
    position: Position,
  ) {
    let mut commented = None;

    while let Some(comment) =
      self.comments.pop_front_if(|comment| comment.start < next)
    {
      let lines = Self::lines(&self.source[previous..comment.start]);

      if !self.output.is_empty()
        && (position != Position::First || commented.is_some())
      {
        if lines > 0 {
          self.newline(indent, lines > 1);
        } else {
          self.output.push(' ');
        }
      }

      let text = comment.text(self.source).trim_end();

      self.output.push_str(text);

      commented = Some(text.starts_with(';'));

      previous = comment.end;
    }

    let lines = Self::lines(&self.source[previous..next]);

    match (position, commented) {
      (Position::First | Position::Last, None)
      | (Position::Last, Some(false)) => {}
      (Position::Last, Some(true)) => self.newline(indent, false),
      (Position::First | Position::Middle { .. }, _)
        if lines > 0 || position == Position::Middle { forced: true } =>
      {
        self.newline(indent, lines > 1);
      }
      (Position::First | Position::Middle { .. }, _) => self.output.push(' '),
    }
  }

  fn sequence(
    &mut self,
    bracket: Bracket,
    items: &[Datum],
    span: Span,
    indent: usize,
    stride: Option<usize>,
  ) {
    let bindings = if bracket == Bracket::Round {
      Self::bindings(items)
    } else {
      None
    };

    self.output.push(bracket.open());

    let mut previous = span.start + 1;

    for (i, item) in items.iter().enumerate() {
      let position = if i == 0 {
        Position::First
      } else {
        Position::Middle {
          forced: stride.is_some()
            && matches!(item.kind, DatumKind::Arm { .. })
            || item.kind != DatumKind::Ellipsis
              && match stride {
                Some(stride) if bracket == Bracket::Round && stride == 1 => {
                  i > 1
                }
                Some(stride) => i % stride == 0,
                None => false,
              },
        }
      };

      self.separate(previous, item.span.start, indent, position);

      if bindings == Some(i)
        && let DatumKind::Form(bindings) = &item.kind
      {
        let stride = self.overflows(item).then_some(2);

        self.sequence(
          Bracket::Round,
          bindings,
          item.span,
          self.column() + 1,
          stride,
        );
      } else {
        self.datum(item);
      }

      previous = item.span.end;
    }

    self.separate(previous, span.end - 1, indent, Position::Last);

    self.output.push(bracket.close());
  }
}

#[cfg(test)]
mod tests {
  use {super::*, pretty_assertions::assert_eq};

  #[track_caller]
  fn case(source: &str, expected: &str) {
    assert_eq!(format("foo", source).unwrap(), expected);
    assert_eq!(format("foo", expected).unwrap(), expected);
  }

  #[test]
  fn comments() {
    case("", "");
    case("; foo", "; foo\n");
    case(
      "\n\n; foo\n\n\n\n; bar\na;baz\n",
      "; foo\n\n; bar\na ;baz\n",
    );
    case("(foo ; bar\n)", "(foo ; bar\n  )\n");
    case("(; foo\nbar)", "(; foo\n  bar)\n");
    case("(foo #;(bar  baz) bob)", "(foo #;(bar  baz) bob)\n");
    case(
      "\"{(foo #;bar baz)}\" ; bob",
      "\"{(foo #;bar baz)}\" ; bob\n",
    );
    case("(foo\n;bar\nbaz)", "(foo\n  ;bar\n  baz)\n");
    case("(foo ;bar\rbaz)", "(foo ;bar\n  baz)\n");
    case(
      "#;(allow unused-variable)\n(define (foo bar) 1)",
      "#;(allow unused-variable)\n(define (foo bar) 1)\n",
    );
    case(
      "(define (foo bar)\n  #;(allow unused-variable)\n  (let (x 1) x))",
      "(define (foo bar)\n  #;(allow unused-variable)\n  (let (x 1) x))\n",
    );
  }

  #[test]
  fn encodings() {
    case("\u{feff}foo", "foo\n");
    case(";a\r\n(b\r\nc)", ";a\r\n(b\r\n  c)\r\n");
    case(";a\r\n(b\nc)", ";a\n(b\n  c)\n");

    assert!(format("foo", "foo \u{feff}").is_err());
  }

  #[test]
  fn line_breaks_are_kept() {
    case(
      "(define  (foo)\n\n\n(bar\nbaz\n)\n)",
      "(define (foo)\n\n  (bar\n    baz))\n",
    );
    case("[1 2\n3 4]", "[1 2\n 3 4]\n");
    case("{ a: 1\nb:\n2 }", "{a: 1\n b:\n   2}\n");
    case("(let (a 1\nb 2)\nfoo)", "(let (a 1\n      b 2)\n  foo)\n");
    case(
      "(let loop (a 1\nb 2)\nfoo)",
      "(let loop (a 1\n           b 2)\n  foo)\n",
    );
    case(
      "(match foo\na   =>   1\nb =>\n2)",
      "(match foo\n  a => 1\n  b =>\n    2)\n",
    );
    case("a b", "a\nb\n");
    case("(a &   b)  '( c )", "(a & b)\n'(c)\n");
    case("(a b).c.d", "(a b).c.d\n");
  }

  #[test]
  fn long_lines_are_broken() {
    let long = "a".repeat(30);

    case(
      &format!("(foo {long} {long} {long} ...)"),
      &format!("(foo {long}\n  {long}\n  {long} ...)\n"),
    );
    case(
      &format!("[{long} {long} {long}]"),
      &format!("[{long}\n {long}\n {long}]\n"),
    );
    case(
      &format!("[{long} {long} {long}\n]"),
      &format!("[{long}\n {long}\n {long}]\n"),
    );
    case(
      &format!("(let ({long} 1 {long} 2 b 3 c 4 e 5) d)"),
      &format!(
        "(let ({long} 1\n      {long} 2\n      b 3\n      c 4\n      e 5)\n  d)\n"
      ),
    );
    case(
      &format!("(cond ({long} {long}) => ({long} b))"),
      &format!("(cond\n  ({long} {long}) =>\n    ({long} b))\n"),
    );
  }
}
