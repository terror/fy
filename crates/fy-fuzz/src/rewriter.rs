use super::*;

#[derive(Default)]
pub(crate) struct Rewriter {
  edits: Vec<Edit>,
}

impl Rewriter {
  const MACROS: &'static str = "\
(macro (if-macro v1 v2 v3) (if v1 v2 v3))
(macro (let-macro v1 v2 ...) (let v1 v2 ...))
(macro (plus-macro v1 v2) (let (v3 v1 v4 v2) (+ v3 v4)))
(macro same-macro
  (same-macro) => nil
  (same-macro v1) => (let (v2 v1) (when false (set! v2 nil)) v2)
  (same-macro v1 v2 ...) => (same-macro v2 ...))
";

  fn form(&mut self, datum: &Datum, items: &[Datum]) {
    let Some((head, items)) = items.split_first() else {
      return;
    };

    let DatumKind::Symbol(name) = &head.kind else {
      return;
    };

    match (name.text.as_str(), items) {
      ("define" | "for" | "fn" | "let", [target, body @ ..]) => {
        if name == "let" && matches!(target.kind, DatumKind::Form(_)) {
          self.rename(head, "let-macro");
        }

        self.visit_all(body);
      }
      ("if", [_, _, _]) => {
        self.rename(head, "if-macro");
        self.visit_all(items);
      }
      ("match", [value, arms @ ..]) => {
        self.visit(value);

        for arm in arms {
          if let DatumKind::Arm { result, .. } = &arm.kind {
            self.visit(result);
          }
        }
      }
      ("+", [left, right])
        if !matches!(left.kind, DatumKind::Spread(_))
          && !matches!(right.kind, DatumKind::Spread(_)) =>
      {
        self.rename(head, "plus-macro");
        self.visit_all(items);
      }
      ("fold" | "map" | "print" | "put" | "range" | "string", _) => {
        self.wrap(datum.span);
        self.visit_all(items);
      }
      ("begin" | "unless" | "when" | "while", _) => self.visit_all(items),
      _ => {}
    }
  }

  fn rename(&mut self, head: &Datum, name: &str) {
    self.edits.push(Edit {
      span: head.span,
      text: name.into(),
    });
  }

  pub(crate) fn rewrite(source: &str, data: &[Datum]) -> String {
    let mut rewriter = Self::default();

    rewriter.visit_all(data);

    rewriter.edits.sort_by_key(|edit| edit.span.start);

    let source = rewriter
      .edits
      .iter()
      .rev()
      .fold(source.to_string(), |source, edit| edit.apply(&source));

    format!("{}{source}", Self::MACROS)
  }

  fn visit(&mut self, datum: &Datum) {
    if let DatumKind::Form(items) = &datum.kind {
      self.form(datum, items);
    }
  }

  fn visit_all(&mut self, data: &[Datum]) {
    for datum in data {
      self.visit(datum);
    }
  }

  fn wrap(&mut self, span: Span) {
    self.edits.extend([
      Edit {
        span: Span::new(span.start, span.start),
        text: "(same-macro ".into(),
      },
      Edit {
        span: Span::new(span.end, span.end),
        text: ")".into(),
      },
    ]);
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn rewrite() {
    let source = "(let (a (+ 1 2)) (if a (print (+ a 1)) 2))";

    assert_eq!(
      Rewriter::rewrite(source, &fy_syntax::parse("foo", source).unwrap().data),
      format!(
        "{}(let-macro (a (+ 1 2)) (if-macro a (same-macro (print (plus-macro a 1))) 2))",
        Rewriter::MACROS
      )
    );
  }
}
