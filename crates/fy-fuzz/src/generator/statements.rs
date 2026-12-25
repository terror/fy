use super::*;

impl Generator<'_, '_> {
  fn assignable(&mut self) -> (String, Kind) {
    let index = self.choose(self.variables.len());

    self.variables[index].clone()
  }

  fn loop_statement(&mut self, depth: usize) -> String {
    let (index, value) = (self.name(), self.name());

    let count = self.choose(5);

    let body = self.scoped(vec![(value.clone(), Kind::Integer)], |this| {
      this.statement(depth)
    });

    format!(
      "(begin (define {index} 0) (while (< {index} {count}) (let ({value} {index}) {body}) (set! {index} (+ {index} 1))))"
    )
  }

  fn recursive_function(
    &mut self,
    name: &str,
    other: &str,
    result: Kind,
  ) -> String {
    let (count, value) = (self.name(), self.name());

    let depth = Self::DEPTH - 2;

    self.scoped(vec![(value.clone(), result)], |this| {
      let base = this.expression(result, depth);

      let step = this.expression(result, depth);

      let call = format!("({other} (- {count} 1) {step})");

      let next = if this.choose(2) == 0 {
        call
      } else {
        let inner = this.name();

        let body = this.body(vec![(inner.clone(), result)], result, depth);

        format!("(let ({inner} {call}) {body})")
      };

      format!(
        "(define ({name} {count} {value}) (if (<= {count} 0) {base} {next}))"
      )
    })
  }

  fn recursive_functions(&mut self) -> String {
    let result = self.kind();

    let count = self.functions.len();

    let (first, second) = (format!("f{count}"), format!("f{}", count + 1));

    let [first_definition, second_definition] =
      [(&first, &second), (&second, &first)]
        .map(|(name, other)| self.recursive_function(name, other, result));

    for name in [first, second] {
      self.functions.push(Signature {
        label: None,
        name,
        parameters: vec![Kind::Integer, result],
        recursive: true,
        result,
      });
    }

    format!("{first_definition}\n{second_definition}")
  }

  fn shown(&mut self, value: &str) -> String {
    if self.choose(16) == 15 {
      format!("(print {value})")
    } else {
      format!("(print (try {value} (catch raised => [\"raised\" raised])))")
    }
  }

  pub(super) fn statement(&mut self, depth: usize) -> String {
    let depth = depth.saturating_sub(1);

    match self.choose(8) {
      1 if !self.variables.is_empty() => {
        let (name, kind) = self.assignable();

        let value = self.expression(kind, depth);

        format!("(set! {name} {value})")
      }
      2 => {
        let list = self.expression(Kind::List, depth);
        let name = self.name();
        let body =
          self.body(vec![(name.clone(), Kind::Integer)], Kind::String, depth);
        format!("(for ({name} {list}) (print {body}))")
      }
      3 => {
        let test = self.expression(Kind::Boolean, depth);
        let value = self.expression(Kind::Integer, depth);
        let name = self.pick(&["when", "unless"]);
        format!("({name} {test} (print {value}))")
      }
      4 if depth > 0 => self.loop_statement(depth),
      5 if !self.variables.is_empty() => {
        let (name, kind) = self.assignable();

        let change = self.function(&[kind], kind, depth);

        format!("(update! {name} {change})")
      }
      6 => {
        let test = self.expression(Kind::Boolean, depth);
        let kind = self.kind();
        let value = self.expression(kind, depth);
        format!("(when {test} (raise {value}))")
      }
      _ => {
        let kind = self.kind();
        self.call("print", &[kind], depth)
      }
    }
  }

  fn top_function(&mut self) -> String {
    let name = format!("f{}", self.functions.len());

    let kinds = (0..self.choose(4))
      .map(|_| self.kind())
      .collect::<Vec<Kind>>();

    let result = self.kind();

    let mut names = kinds
      .iter()
      .map(|kind| (self.name(), *kind))
      .collect::<Vec<(String, Kind)>>();

    let parameters = Self::list_names(&names);

    let label = (self.choose(3) == 2).then(|| self.kind());

    let default = label.map_or_else(String::new, |kind| {
      let default = self.body(names.clone(), kind, 1);

      names.push(("label".into(), kind));

      format!(" label: {default}")
    });

    let body = self.scoped(names, |this| {
      let (local, value, kind) = this.variable(Self::DEPTH - 1);

      this.scoped(vec![(local.clone(), kind)], |this| {
        let effect = this.statement(2);

        let body = this.expression(result, Self::DEPTH - 1);

        format!("(define {local} {value}) {effect} {body}")
      })
    });

    let definition = format!("(define ({name} {parameters}{default}) {body})");

    self.functions.push(Signature {
      label,
      name,
      parameters: kinds,
      recursive: false,
      result,
    });

    definition
  }

  pub(super) fn top_level(&mut self) -> String {
    match self.choose(5) {
      0 => {
        let kind = self.kind();
        let value = self.expression(kind, Self::DEPTH);
        self.shown(&value)
      }
      1 => {
        let (name, value, kind) = self.variable(Self::DEPTH);
        let other = self.leaf(kind);
        self.variables.push((name.clone(), kind));
        format!("(define {name} (try {value} (catch _ => {other})))")
      }
      2 => {
        let definition = self.top_function();
        self.with_call(&definition)
      }
      3 => {
        let definitions = self.recursive_functions();
        self.with_call(&definitions)
      }
      _ => {
        let statement = self.statement(Self::DEPTH);
        self.shown(&statement)
      }
    }
  }

  fn with_call(&mut self, definition: &str) -> String {
    let function = self.functions.last().unwrap().clone();
    let call = self.call_to(function, 1);
    format!("{definition}\n{}", self.shown(&call))
  }
}
