use super::*;

thread_local! {
  static LAST: RefCell<Option<Failure>> = const { RefCell::new(None) };
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Failure {
  pub location: String,
  pub message: String,
}

impl Failure {
  const PATIENCE: Duration = Duration::from_secs(20);

  pub fn find(check: Check, source: &str) -> Option<Self> {
    LAST.take();

    if panic::catch_unwind(AssertUnwindSafe(|| check.run(source))).is_ok() {
      return None;
    }

    LAST.take()
  }

  pub fn listen() {
    panic::set_hook(Box::new(|info| {
      LAST.set(Some(Self {
        location: info
          .location()
          .map_or_else(String::new, ToString::to_string),
        message: info.payload_as_str().unwrap_or_default().into(),
      }));
    }));
  }

  #[must_use]
  pub fn shrink(&self, check: Check, source: String) -> String {
    let deadline = Instant::now() + Self::PATIENCE;

    let fails = |source: &str| {
      Instant::now() < deadline
        && fy_syntax::parse("foo", source).is_ok()
        && Self::find(check, source)
          .is_some_and(|failure| failure.location == self.location)
    };

    iter::successors(Some(source), |source| {
      Self::simpler(source).find(|source| fails(source))
    })
    .last()
    .unwrap()
  }

  fn simpler(source: &str) -> impl Iterator<Item = String> {
    const PLAIN: [&str; 6] = ["", "0", "nil", "[]", "false", "\"\""];

    let mut spans = Self::spans(source);

    spans.sort_by_key(|span| cmp::Reverse(span.end - span.start));

    let inner = spans.clone();

    spans.into_iter().flat_map(move |outer| {
      let inner = inner
        .iter()
        .filter(|span| outer.start < span.start && span.end <= outer.end)
        .map(|span| &source[span.start..span.end])
        .take(50)
        .collect::<Vec<&str>>();

      PLAIN
        .into_iter()
        .chain(inner)
        .filter(|text| text.len() < outer.end - outer.start)
        .map(|text| {
          format!("{}{text}{}", &source[..outer.start], &source[outer.end..])
        })
        .collect::<Vec<String>>()
    })
  }

  fn spans(source: &str) -> Vec<Span> {
    let mut opened = Vec::new();

    let mut spans = Vec::new();

    let mut word = 0;

    for (index, c) in source.char_indices() {
      let next = index + c.len_utf8();

      if c.is_whitespace() || matches!(c, '(' | '[' | '{' | ')' | ']' | '}') {
        if word < index {
          spans.push(Span::new(word, index));
        }

        word = next;
      }

      match c {
        '(' | '[' | '{' => opened.push(index),
        ')' | ']' | '}' => {
          spans.extend(opened.pop().map(|start| Span::new(start, next)));
        }
        _ => {}
      }
    }

    spans
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn simpler() {
    assert_eq!(
      Failure::simpler("(foo [1])").collect::<Vec<String>>(),
      [
        "",
        "0",
        "nil",
        "[]",
        "false",
        "\"\"",
        "foo",
        "[1]",
        "1",
        "( [1])",
        "(0 [1])",
        "([] [1])",
        "(\"\" [1])",
        "(foo )",
        "(foo 0)",
        "(foo [])",
        "(foo \"\")",
        "(foo 1)",
        "(foo [])",
      ]
    );
  }
}
