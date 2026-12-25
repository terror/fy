use super::*;

mod groups;
mod strings;
mod words;

pub(crate) struct Parser<'a> {
  aborted: bool,
  errors: Vec<SyntaxError>,
  limit: usize,
  position: usize,
  recover: bool,
  recovered: bool,
  source: &'a str,
  stack: Vec<Option<Bracket>>,
  unclosed: Option<(char, usize)>,
}

impl<'a> Parser<'a> {
  const MAX_DEPTH: usize = 128;

  fn abort(&mut self) -> Child {
    let start = self.position;

    if !self.aborted {
      self.error(SyntaxErrorKind::Nesting, Span::new(start, start + 1));
    }

    self.aborted = true;

    self.token(SyntaxKind::Error, Tag::Error, self.limit - start)
  }

  fn boundary(&mut self) {
    if let Some(character) = self.peek()
      && !character.is_trivia()
      && !character.is_closer()
    {
      self.error(
        SyntaxErrorKind::Adjacent { character },
        Span::new(self.position, self.position + character.len_utf8()),
      );
    }
  }

  fn brackets(&mut self, bracket: Bracket) -> Child {
    let start = self.position;

    if self.stack.len() >= Self::MAX_DEPTH {
      return self.abort();
    }

    let opener = self.token(SyntaxKind::Opener, Tag::Datum, 1);

    self.stack.push(Some(bracket));

    let (children, closed) = self.children(Some(bracket));

    self.stack.pop();

    if closed {
      self.report_unclosed();
    } else {
      self.unclosed = Some((bracket.open(), start));
    }

    let mut children = iter::once(opener)
      .chain(self.group(bracket, children))
      .collect::<Vec<Child>>();

    if closed {
      children.push(self.token(SyntaxKind::Closer, Tag::Datum, 1));
    }

    let form = Child::node(bracket.kind(), Tag::Datum, children);

    if !closed {
      return form;
    }

    if bracket == Bracket::Round && self.peek() == Some('.') {
      let start = self.position;

      let word = self.word();

      let mut children = vec![form];

      children.extend(self.fields(word, start));

      self.boundary();

      return Child::node(SyntaxKind::Path, Tag::Datum, children);
    }

    self.boundary();

    form
  }

  fn children(&mut self, bracket: Option<Bracket>) -> (Vec<Child>, bool) {
    let mut children = Vec::new();

    loop {
      self.trivia(&mut children);

      let Some(character) = self.peek() else {
        return (children, false);
      };

      if character.is_closer() {
        if bracket.is_some_and(|bracket| bracket.close() == character) {
          return (children, true);
        }

        if self
          .stack
          .iter()
          .flatten()
          .any(|bracket| bracket.close() == character)
        {
          return (children, false);
        }

        self.error(
          SyntaxErrorKind::UnexpectedCharacter { character },
          Span::new(self.position, self.position + 1),
        );

        children.push(self.token(SyntaxKind::Error, Tag::Error, 1));
      } else if self.recover
        && character == '('
        && !self.stack.is_empty()
        && self.source[..self.position].ends_with(['\n', '\r'])
      {
        return (children, false);
      } else {
        children.push(self.element());
      }

      if bracket.is_none() {
        self.recovered |= self.unclosed.is_some();
        self.report_unclosed();
      }
    }
  }

  fn datum(&mut self) -> Child {
    let child = self.element();

    self.misplaced(&child);

    child
  }

  fn datum_comment(&mut self) -> Child {
    if self.stack.len() >= Self::MAX_DEPTH {
      return self.abort();
    }

    let marker = self.token(SyntaxKind::DatumCommentMarker, Tag::Trivia, 2);

    let span = marker.span;

    let mut comment = vec![marker];

    self.stack.push(None);

    self.trivia(&mut comment);

    if self.peek().is_none_or(CharExt::is_closer) {
      if !self.aborted {
        self.error(SyntaxErrorKind::MissingValue { text: "#;" }, span);
      }
    } else {
      let datum = self.datum();

      comment.push(datum);
    }

    self.stack.pop();

    Child::node(SyntaxKind::DatumComment, Tag::Trivia, comment)
  }

  fn element(&mut self) -> Child {
    let start = self.position;

    let character = self.peek().unwrap();

    if let Some(bracket) = Bracket::from_open(character) {
      return self.brackets(bracket);
    }

    if let Some(prefix) = Prefix::ALL
      .iter()
      .find(|prefix| self.rest().starts_with(prefix.text()))
    {
      return self.prefixed(*prefix);
    }

    if ["\"", "r\"", "r#\""]
      .iter()
      .any(|quote| self.rest().starts_with(quote))
    {
      return self.string();
    }

    let word = self.word();

    if self.peek() == Some('(')
      && word.chars().all(CharExt::is_symbol_character)
    {
      self.error(
        SyntaxErrorKind::Call { name: word.into() },
        Span::new(start, self.position),
      );
    } else {
      self.boundary();
    }

    self.classify(word, start)
  }

  fn error(&mut self, kind: SyntaxErrorKind, span: Span) {
    self.errors.push(SyntaxError { kind, span });
  }

  fn leaf(kind: SyntaxKind, tag: Tag, text: &str, start: usize) -> Child {
    Child {
      element: NodeOrToken::Token(GreenToken::new(kind.into(), text)),
      span: Span::new(start, start + text.len()),
      tag,
    }
  }

  fn misplaced(&mut self, child: &Child) {
    let kind = match child.tag {
      Tag::Ampersand => SyntaxErrorKind::MisplacedSpread,
      Tag::Arm | Tag::Arrow => SyntaxErrorKind::MisplacedArrow,
      Tag::Datum | Tag::Error | Tag::Trivia => return,
      Tag::Ellipsis => SyntaxErrorKind::MisplacedEllipsis,
      Tag::Label => SyntaxErrorKind::UnexpectedLabel,
    };

    self.error(kind, child.span);
  }

  pub(crate) fn new(
    source: &'a str,
    recover: bool,
    stack: Vec<Option<Bracket>>,
  ) -> Self {
    Self {
      aborted: false,
      errors: Vec::new(),
      limit: source.len(),
      position: 0,
      recover,
      recovered: recover,
      source,
      stack,
      unclosed: None,
    }
  }

  pub(crate) fn parse(mut self) -> Parse {
    let (children, _) = self.children(None);

    for child in &children {
      self.misplaced(child);
    }

    let green =
      match Child::node(SyntaxKind::Root, Tag::Datum, children).element {
        NodeOrToken::Node(node) => node,
        NodeOrToken::Token(_) => unreachable!("roots are nodes"),
      };

    Parse {
      errors: SyntaxError::sort(self.errors),
      green,
      recovered: self.recovered || self.aborted,
    }
  }

  pub(crate) fn parse_brackets(
    mut self,
    bracket: Bracket,
  ) -> Option<(GreenNode, Vec<SyntaxError>)> {
    let child = self.brackets(bracket);

    match child.element {
      NodeOrToken::Node(node)
        if self.position == self.source.len()
          && self.unclosed.is_none()
          && !self.aborted
          && !self.errors.iter().any(SyntaxError::is_open_ended)
          && node.kind() == bracket.kind().into() =>
      {
        Some((node, self.errors))
      }
      _ => None,
    }
  }

  fn peek(&self) -> Option<char> {
    self.rest().chars().next()
  }

  fn prefixed(&mut self, prefix: Prefix) -> Child {
    let start = self.position;

    if self.stack.len() >= Self::MAX_DEPTH {
      return self.abort();
    }

    let token = self.token(SyntaxKind::Prefix, Tag::Datum, prefix.text().len());

    if self.peek().is_none_or(|c| c.is_trivia() || c.is_closer()) {
      self.error(
        SyntaxErrorKind::MissingValue {
          text: prefix.text(),
        },
        Span::new(start, self.position),
      );

      return Child::node(SyntaxKind::Prefixed, Tag::Error, vec![token]);
    }

    self.stack.push(None);

    let datum = self.datum();

    self.stack.pop();

    Child::node(SyntaxKind::Prefixed, Tag::Datum, vec![token, datum])
  }

  fn report_unclosed(&mut self) {
    if let Some((character, start)) = self.unclosed.take()
      && !self.aborted
    {
      self.error(
        SyntaxErrorKind::Unclosed { character },
        Span::new(start, start + 1),
      );
    }
  }

  fn rest(&self) -> &'a str {
    &self.source[self.position..self.limit]
  }

  fn token(&mut self, kind: SyntaxKind, tag: Tag, length: usize) -> Child {
    let start = self.position;

    self.position += length;

    Self::leaf(kind, tag, &self.source[start..self.position], start)
  }

  fn trivia(&mut self, children: &mut Vec<Child>) {
    loop {
      let rest = self.rest();

      let whitespace = rest
        .char_indices()
        .find(|(i, c)| match c {
          ' ' | '\t' | '\n' | '\r' => false,
          '\u{feff}' => self.position + i > 0,
          _ => true,
        })
        .map_or(rest.len(), |(i, _)| i);

      if whitespace > 0 {
        children.push(self.token(
          SyntaxKind::Whitespace,
          Tag::Trivia,
          whitespace,
        ));
      } else if rest.starts_with(';') {
        let length = rest.find(['\n', '\r']).unwrap_or(rest.len());

        children.push(self.token(SyntaxKind::Comment, Tag::Trivia, length));
      } else if rest.starts_with("#;") {
        let comment = self.datum_comment();

        children.push(comment);
      } else {
        return;
      }
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn dump(datum: &Datum) -> String {
    let join =
      |items: &[Datum]| items.iter().map(dump).collect::<Vec<_>>().join(" ");

    match &datum.kind {
      DatumKind::Accessor(name) => format!("(. {name})"),
      DatumKind::Arm { pattern, result } => {
        format!("(=> {} {})", dump(pattern), dump(result))
      }
      DatumKind::Boolean(value) => value.to_string(),
      DatumKind::Ellipsis => "...".into(),
      DatumKind::Float(value) => format!("{value:?}"),
      DatumKind::Form(items) => format!("({})", join(items)),
      DatumKind::Integer(value) => value.to_string(),
      DatumKind::List(items) => format!("[{}]", join(items)),
      DatumKind::Map(items) => format!("{{{}}}", join(items)),
      DatumKind::Nil => "nil".into(),
      DatumKind::Pair { key, value, .. } => {
        let key = match key {
          Key::Integer(key) => key.to_string(),
          Key::String(key) => format!("{key:?}"),
          Key::Symbol(key) => key.to_string(),
        };

        match value {
          Some(value) => format!("(: {key} {})", dump(value)),
          None => format!("(: {key})"),
        }
      }
      DatumKind::Path { fields, object } => {
        format!("(. {} {})", dump(object), fields.join(" "))
      }
      DatumKind::Prefixed { datum, prefix } => {
        format!("{}{}", prefix.text(), dump(datum))
      }
      DatumKind::Spread(datum) => format!("(& {})", dump(datum)),
      DatumKind::String(segments) => format!(
        "<{}>",
        segments
          .iter()
          .map(|segment| match segment {
            Segment::Hole(datum) => dump(datum),
            Segment::Text(text) => format!("{text:?}"),
          })
          .collect::<Vec<_>>()
          .join(" ")
      ),
      DatumKind::Symbol(name) => name.to_string(),
    }
  }

  #[test]
  fn errors() {
    #[track_caller]
    fn case(source: &str, expected: &[(&str, &str)]) {
      let parse = Parse::new(source);

      assert_eq!(parse.green.to_string(), source);

      assert_eq!(
        parse
          .errors
          .iter()
          .map(|error| (error.span.text(source), error.kind.to_string()))
          .collect::<Vec<_>>(),
        expected
          .iter()
          .map(|(text, message)| (*text, message.replace('~', "`")))
          .collect::<Vec<_>>()
      );
    }

    const ARROW: &str = "~=>~ must be between a pattern and a result in ~( )~";
    const ENTRY: &str = "maps hold ~key: value~ entries";
    const LABEL: &str = "labels can't be used here";
    const SPREAD: &str = "~&~ must come before a name or value inside brackets";

    case("(foo", &[("(", "~(~ is never closed")]);
    case("(foo [bar", &[("(", "~(~ is never closed")]);
    case("(foo [bar)", &[("[", "~[~ is never closed")]);
    case("foo)", &[(")", "unexpected ~)~")]);
    case("foo(1)", &[("foo", "calls are written ~(foo ...)~")]);
    case("1\"a\"", &[("\"", "expected a space before ~\"~")]);
    case("[1](a)", &[("(", "expected a space before ~(~")]);
    case("1x", &[("1x", "invalid number ~1x~")]);
    case("1._5", &[("1._5", "invalid number ~1._5~")]);
    case("0x+5", &[("0x+5", "invalid number ~0x+5~")]);
    case("+5", &[("+5", "invalid number ~+5~")]);
    case(".5", &[("5", "invalid name ~5~")]);
    case("a..b", &[(".", "expected a name after ~.~")]);
    case("(a b).", &[(".", "expected a name after ~.~")]);
    case("(x:1)", &[("x:1", "invalid name ~x:1~")]);
    case("(nil: 1)", &[("nil", "invalid name ~nil~")]);
    case(
      "9223372036854775808",
      &[("9223372036854775808", "number is out of range")],
    );
    case("-1e999", &[("-1e999", "number is out of range")]);
    case("(')", &[("'", "expected a value after ~'~")]);
    case("(#;)", &[("#;", "expected a value after ~#;~")]);
    case("x:", &[("x:", LABEL)]);
    case("[x: 1]", &[("x:", LABEL)]);
    case("(\"x\": 1)", &[("\"x\":", LABEL)]);
    case("{1}", &[("1", ENTRY)]);
    case("{1:}", &[("1:", ENTRY)]);
    case(
      "{\"{a}\": 1}",
      &[("\"{a}\":", "labels can't contain holes")],
    );
    case("(foo &)", &[("&", SPREAD)]);
    case("& a", &[("&", SPREAD)]);
    case(
      "(... a)",
      &[("...", "~...~ must follow something to repeat")],
    );
    case("(=> a)", &[("=>", ARROW)]);
    case("(a =>)", &[("=>", ARROW)]);
    case("(a => b => c)", &[("=>", ARROW)]);
    case("(a: 1 => c)", &[("=>", ARROW)]);
    case("[a => b]", &[("=>", ARROW)]);
    case("a => b", &[("=>", ARROW)]);
    case("\"foo\nbar", &[("\"", "string is never closed")]);
    case("r\"foo\nbar", &[("r\"", "string is never closed")]);
    case("\"\"\"\nfoo", &[("\"\"\"", "string is never closed")]);
    case("\"\\d\"", &[("\\d", "unknown escape ~\\d~")]);
    case(
      "\"\\u{110000}\"",
      &[("\\u{110000}", "unknown escape ~\\u~")],
    );
    case(
      "\"{}\"",
      &[("{}", "hole is empty, write ~\\{~ for a literal brace")],
    );
    case(
      "\"a{3}\"",
      &[(
        "{3}",
        "hole contains only a literal, write ~\\{~ for a literal brace",
      )],
    );
    case("\"{a b}\"", &[("b", "holes hold a single value")]);
    case(
      "\"{(a\nb)}\"",
      &[
        ("\"", "string is never closed"),
        ("{", "~{~ is never closed"),
        (")", "unexpected ~)~"),
        ("}", "unexpected ~}~"),
        ("\"", "string is never closed"),
      ],
    );
    case(
      "\"\"\"a\"\"\"",
      &[
        ("\"\"\"", "~\"\"\"~ must be on a line of its own"),
        ("\"\"\"", "~\"\"\"~ must be on a line of its own"),
      ],
    );
    case(
      "\"\"\"\na\n  \"\"\"",
      &[("a", "line is indented less than the closing ~\"\"\"~")],
    );
    case(&"(".repeat(129), &[("(", "brackets are nested too deeply")]);
    case(&"'".repeat(129), &[("'", "brackets are nested too deeply")]);
    case(
      &"#;".repeat(129),
      &[("#", "brackets are nested too deeply")],
    );
  }

  #[test]
  fn parsing() {
    #[track_caller]
    fn case(source: &str, expected: &str) {
      assert_eq!(
        parse("foo", source)
          .unwrap()
          .data
          .iter()
          .map(dump)
          .collect::<Vec<_>>()
          .join(" "),
        expected
      );
    }

    case("", "");
    case("- -> -x x-1 *", "- -> -x x-1 *");
    case("1 -5 1_000 0xff -0x1", "1 -5 1000 255 -1");
    case("-9223372036854775808", "-9223372036854775808");
    case(
      "1.5 -1e3 1.5e-1 +inf -inf +nan",
      "1.5 -1000.0 0.15 inf -inf NaN",
    );
    case("true false nil", "true false nil");
    case("a.b.c .name (f x).a.b", "(. a b c) (. name) (. (f x) a b)");
    case("'a.b `(a ,b ,@c)", "'(. a b) `(a ,b ,@c)");
    case("(f a: 1 b: c: & d)", "(f (: a 1) (: b) (: c) (& d))");
    case("(f a: ...)", "(f (: a) ...)");
    case("[1 & a]", "[1 (& a)]");
    case(
      "{a: 1 \"b\": 2 3: 4 & c (: d e) ...}",
      "{(: a 1) (: \"b\" 2) (: 3 4) (& c) (: d e) ...}",
    );
    case(
      "(match x a => 1 [b] => 2 ...)",
      "(match x (=> a 1) (=> [b] 2) ...)",
    );
    case("a ; foo\n#;(b ; c\n) d", "a d");
    case(r#""a\n\{{b.c}\u{41}" """#, r#"<"a\n{" (. b c) "A"> <>"#);
    case(r#""{(f "x")}""#, r#"<(f <"x">)>"#);
    case(r##"r"\d{3}" r#"a"b"#"##, r#"<"\\d{3}"> <"a\"b">"#);
    case(
      "\"\"\"\n  a\n\n    \"{b}\"\n  c\n  \"\"\"",
      r#"<"a\n\n  \"" b "\"\nc">"#,
    );
  }
}
