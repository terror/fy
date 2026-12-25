use super::*;

pub(crate) struct Generator<'a, 'b> {
  count: usize,
  functions: Vec<Signature>,
  input: &'b mut Unstructured<'a>,
  variables: Vec<(String, Kind)>,
}

impl<'a, 'b> Generator<'a, 'b> {
  const DEPTH: usize = 5;
  const KEYS: [&'static str; 3] = ["a", "b", "c"];
  const STATEMENTS: usize = 12;

  fn arm(&mut self, of: Kind, kind: Kind, depth: usize) -> String {
    let mut names = Vec::new();

    let pattern = self.pattern(of, 2, &mut names);

    self.scoped(names, |this| {
      let pattern = if this.choose(4) == 3 {
        let guard = this.expression(Kind::Boolean, depth);
        format!("(when {pattern} {guard})")
      } else {
        pattern
      };

      format!("{pattern} => {}", this.expression(kind, depth))
    })
  }

  fn assignable(&mut self) -> (String, Kind) {
    let index = self.choose(self.variables.len());

    self.variables[index].clone()
  }

  fn body(
    &mut self,
    names: Vec<(String, Kind)>,
    kind: Kind,
    depth: usize,
  ) -> String {
    self.scoped(names, |this| this.expression(kind, depth))
  }

  fn boolean(&mut self, depth: usize) -> String {
    match self.choose(14) {
      0 => self.leaf(Kind::Boolean),
      1 => {
        let operator = self.pick(&["<", "<=", ">", ">="]);
        let kind = self.pick(&[Kind::Integer, Kind::String]);
        self.call(operator, &[kind, kind], depth)
      }
      2 => {
        let kind = self.kind();
        self.call("=", &[kind, kind], depth)
      }
      3 => {
        let kind = self.kind();
        self.call("not", &[kind], depth)
      }
      4 => self.call("and", &[Kind::Boolean, Kind::Boolean], depth),
      5 => self.call("or", &[Kind::Boolean, Kind::Boolean], depth),
      6 => self.call("contains?", &[Kind::List, Kind::Integer], depth),
      7 => {
        let map = self.expression(Kind::Map, depth);
        let index = self.choose(41).to_string();
        let key = self.map_key(&index);
        format!("(contains? {map} {key})")
      }
      8 => {
        let list = self.expression(Kind::List, depth);
        let test = self.function(&[Kind::Integer], Kind::Boolean, depth);
        let name = self.pick(&["all?", "any?"]);
        format!("({name} {list} {test})")
      }
      9 => {
        let name = self.pick(&["contains?", "ends-with?", "starts-with?"]);
        self.call(name, &[Kind::String, Kind::String], depth)
      }
      10 => {
        let kind = self.kind();

        let name = self.pick(&[
          "Point?",
          "boolean?",
          "float?",
          "function?",
          "integer?",
          "list?",
          "map?",
          "nil?",
          "number?",
          "string?",
        ]);

        self.call(name, &[kind], depth)
      }
      11 => {
        let kind = self.pick(&[Kind::Map, Kind::String]);
        self.call("empty?", &[kind], depth)
      }
      12 => self.call("<", &[Kind::Integer; 3], depth),
      _ => self.call("empty?", &[Kind::List], depth),
    }
  }

  fn call(&mut self, name: &str, kinds: &[Kind], depth: usize) -> String {
    kinds.iter().fold(format!("({name}"), |call, kind| {
      format!("{call} {}", self.expression(*kind, depth))
    }) + ")"
  }

  fn call_to(&mut self, function: Signature, depth: usize) -> String {
    let Signature {
      label,
      name,
      parameters,
      recursive,
      result: _,
    } = function;

    let call = if recursive {
      let count = self.choose(20);
      self.call(&format!("{name} {count}"), &parameters[1..], depth)
    } else {
      self.call(&name, &parameters, depth)
    };

    match label {
      Some(kind) if self.choose(2) == 1 => {
        let value = self.expression(kind, depth);
        format!("{} label: {value})", &call[..call.len() - 1])
      }
      _ => call,
    }
  }

  fn choose(&mut self, count: usize) -> usize {
    self.input.int_in_range(0..=count - 1).unwrap()
  }

  fn cond(&mut self, kind: Kind, depth: usize) -> String {
    let count = self.choose(3) + 1;

    let arms = self.join(count, |this| {
      let test = this.expression(Kind::Boolean, depth);
      let value = this.expression(kind, depth);
      format!("{test} => {value}")
    });

    let otherwise = self.expression(kind, depth);

    format!("(cond {arms} else => {otherwise})")
  }

  fn expression(&mut self, kind: Kind, depth: usize) -> String {
    let kind = if self.choose(60) == 59 {
      self.kind()
    } else {
      kind
    };

    if depth == 0 {
      return self.leaf(kind);
    }

    let depth = depth - 1;

    match self.choose(22) {
      0..=2 => self.leaf(kind),
      3 => {
        let test = self.expression(Kind::Boolean, depth);
        let then = self.expression(kind, depth);
        let otherwise = self.expression(kind, depth);
        format!("(if {test} {then} {otherwise})")
      }
      4 => {
        let (name, value, inner) = self.variable(depth);
        let body = self.body(vec![(name.clone(), inner)], kind, depth);
        format!("(let ({name} {value}) {body})")
      }
      5 | 6 => self.user_call(kind, depth),
      7 => self.recovery(kind, depth),
      8 | 9 => self.matching(kind, depth),
      10 => {
        let effect = self.statement(depth);
        let body = self.expression(kind, depth);
        format!("(begin {effect} {body})")
      }
      11 => self.named_let(kind, depth),
      12 => self.cond(kind, depth),
      _ => match kind {
        Kind::Boolean => self.boolean(depth),
        Kind::Function => self.function_value(depth),
        Kind::Integer => self.integer(depth),
        Kind::List => self.list(depth),
        Kind::Map => self.map(depth),
        Kind::Point => self.point(depth),
        Kind::String => self.string(depth),
      },
    }
  }

  fn function(
    &mut self,
    parameters: &[Kind],
    result: Kind,
    depth: usize,
  ) -> String {
    let names = parameters
      .iter()
      .map(|kind| (self.name(), *kind))
      .collect::<Vec<(String, Kind)>>();

    let parameters = Self::list_names(&names);

    let body = self.body(names, result, depth);

    format!("(fn ({parameters}) {body})")
  }

  fn function_value(&mut self, depth: usize) -> String {
    if self.choose(3) > 0 {
      return self.function(&[Kind::Integer], Kind::Integer, depth);
    }

    let (total, value) = (self.name(), self.name());

    let start = self.expression(Kind::Integer, depth);

    let step = self.body(
      vec![
        (total.clone(), Kind::Integer),
        (value.clone(), Kind::Integer),
      ],
      Kind::Integer,
      depth,
    );

    format!(
      "(let ({total} {start}) (fn ({value}) (set! {total} (+ {total} {step})) {total}))"
    )
  }

  fn integer(&mut self, depth: usize) -> String {
    match self.choose(22) {
      0 => self.call("+", &[Kind::Integer, Kind::Integer], depth),
      1 => self.call("-", &[Kind::Integer, Kind::Integer], depth),
      2 => self.call("*", &[Kind::Integer, Kind::Integer], depth),
      3 | 4 => {
        let name = self.pick(&["div", "mod"]);
        let left = self.expression(Kind::Integer, depth);

        let right = if self.choose(2) == 0 {
          self.pick(&["-3", "2", "3", "7"]).into()
        } else {
          self.expression(Kind::Integer, depth)
        };

        format!("({name} {left} {right})")
      }
      5 => self.call("length", &[Kind::List], depth),
      6 => self.call("length", &[Kind::String], depth),
      7 => self.call("first", &[Kind::List], depth),
      8 => {
        let list = self.expression(Kind::List, depth);
        let start = self.expression(Kind::Integer, depth);

        let combine =
          self.function(&[Kind::Integer, Kind::Integer], Kind::Integer, depth);

        format!("(fold {list} {start} {combine})")
      }
      9 => {
        let map = self.expression(Kind::Map, depth);
        let key = self.key();
        let default = self.expression(Kind::Integer, depth);
        format!("(get {map} \"{key}\" {default})")
      }
      10 => format!("(length {})", self.large_map(depth)),
      11 => {
        let name = self.pick(&["*", "+", "-", "/"]);
        let count = self.choose(3) + 3;
        self.call(name, &vec![Kind::Integer; count], depth)
      }
      12 => {
        let name =
          self.pick(&["abs", "ceiling", "floor", "round", "sqrt", "-"]);
        self.call(name, &[Kind::Integer], depth)
      }
      13 => {
        let name = self.pick(&["max", "min"]);
        let count = self.choose(4) + 1;
        self.call(name, &vec![Kind::Integer; count], depth)
      }
      14 | 15 => {
        let name = self.name();
        let function = self.expression(Kind::Function, depth);
        let call = self.call(&name, &[Kind::Integer], depth);
        format!("(let ({name} {function}) {call})")
      }
      16 => {
        let value = self.expression(Kind::Integer, depth);

        let count = self.choose(3) + 1;

        let steps = self.join(count, |this| {
          let name = this.pick(&["+", "-", "*", "max", "min"]);
          this.call(name, &[Kind::Integer], depth)
        });

        format!("(-> {value} {steps} abs)")
      }
      17 => {
        let list = self.expression(Kind::List, depth);
        let test = self.function(&[Kind::Integer], Kind::Boolean, depth);
        format!("(find {list} {test})")
      }
      20 => self.call("parse-number", &[Kind::String], depth),
      18 => self.call("/", &[Kind::Integer, Kind::Integer], depth),
      19 => self.member(depth),
      _ => {
        let map = self.expression(Kind::Map, depth);
        let key = self.key();
        format!("(get {map} \"{key}\")")
      }
    }
  }

  fn join(
    &mut self,
    count: usize,
    mut f: impl FnMut(&mut Self) -> String,
  ) -> String {
    (0..count)
      .map(|_| f(self))
      .collect::<Vec<String>>()
      .join(" ")
  }

  fn key(&mut self) -> &'static str {
    self.pick(&Self::KEYS)
  }

  fn kind(&mut self) -> Kind {
    self.pick(&Kind::ALL)
  }

  fn large_map(&mut self, depth: usize) -> String {
    let map = self.expression(Kind::Map, depth);
    let count = self.choose(41);
    let key = self.map_key("i");

    format!("(fold (range 0 {count}) {map} (fn (m i) (put m {key} i)))")
  }

  fn leaf(&mut self, kind: Kind) -> String {
    let names = self
      .variables
      .iter()
      .filter(|(_, other)| *other == kind)
      .map(|(name, _)| name.clone())
      .collect::<Vec<String>>();

    if !names.is_empty() && self.choose(4) > 0 {
      return names[self.choose(names.len())].clone();
    }

    let leaves: &[&str] = match kind {
      Kind::Boolean => &["false", "true"],
      Kind::Function => &["(fn (x) x)", "abs", "(fn (x) (* x 2))", "round"],
      Kind::Integer => &[
        "0",
        "1",
        "1.0",
        "2",
        "3",
        "-1",
        "-7",
        "100",
        "0.5",
        "-2.0",
        "1e300",
        "140737488355327",
        "-140737488355328",
        "9007199254740993",
        "9223372036854775807",
      ],
      Kind::List => &["[]", "[1]", "[1 2 3]", "[3 1 2 1]"],
      Kind::Map => &["{}", "{a: 1}", "{b: 2 a: 3}"],
      Kind::Point => &["(Point 1)", "(Point 2 y: 3)"],
      Kind::String => &[
        r#""""#,
        r#""foo""#,
        r#""ō""#,
        r#""\{\"\n""#,
        r#"" foo Bar ""#,
        r#""0.5""#,
      ],
    };

    self.pick(leaves).into()
  }

  fn list(&mut self, depth: usize) -> String {
    match self.choose(15) {
      0 => {
        let first = self.expression(Kind::Integer, depth);
        let second = self.expression(Kind::Integer, depth);
        format!("[{first} {second}]")
      }
      1 => {
        let first = self.expression(Kind::Integer, depth);
        let rest = self.expression(Kind::List, depth);
        let last = self.expression(Kind::Integer, depth);
        format!("[{first} & {rest} {last}]")
      }
      2 => {
        let list = self.expression(Kind::List, depth);
        let change = self.function(&[Kind::Integer], Kind::Integer, depth);
        format!("(map {list} {change})")
      }
      3 => {
        let list = self.expression(Kind::List, depth);
        let keep = self.function(&[Kind::Integer], Kind::Boolean, depth);
        format!("(filter {list} {keep})")
      }
      4 => self.call("rest", &[Kind::List], depth),
      5 => self.call("cons", &[Kind::Integer, Kind::List], depth),
      6 => self.call("reverse", &[Kind::List], depth),
      7 => self.call("append", &[Kind::List, Kind::List], depth),
      8 => self.call("sort", &[Kind::List], depth),
      9 => {
        let list = self.expression(Kind::List, depth);
        let count = self.choose(4);
        let name = self.pick(&["take", "drop"]);
        format!("({name} {list} {count})")
      }
      10 => {
        let end = self.choose(5);
        format!("(range 0 {end})")
      }
      11 => {
        let list = self.expression(Kind::List, depth);
        let key = self.function(&[Kind::Integer], Kind::Integer, depth);
        format!("(sort-by {list} {key})")
      }
      12 => {
        let (first, second) = (self.name(), self.name());

        let pairs = self.call("zip", &[Kind::List, Kind::List], depth);

        let body = self.body(
          vec![
            (first.clone(), Kind::Integer),
            (second.clone(), Kind::Integer),
          ],
          Kind::Integer,
          depth,
        );

        format!("(map {pairs} (fn ([{first} {second}]) {body}))")
      }
      13 => {
        let list = self.expression(Kind::List, depth);
        let change = self.expression(Kind::Function, depth);
        format!("(map {list} {change})")
      }
      _ => self.call("values", &[Kind::Map], depth),
    }
  }

  fn list_names(names: &[(String, Kind)]) -> String {
    names
      .iter()
      .map(|(name, _)| name.as_str())
      .collect::<Vec<&str>>()
      .join(" ")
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

  fn map(&mut self, depth: usize) -> String {
    match self.choose(8) {
      0 => {
        let first = self.expression(Kind::Integer, depth);
        let second = self.expression(Kind::Integer, depth);
        format!("{{a: {first} b: {second}}}")
      }
      1 => {
        let map = self.expression(Kind::Map, depth);
        let key = self.key();
        let value = self.expression(Kind::Integer, depth);
        format!("(put {map} \"{key}\" {value})")
      }
      2 => {
        let map = self.expression(Kind::Map, depth);
        let key = self.key();
        format!("(remove {map} \"{key}\")")
      }
      3 => {
        let map = self.expression(Kind::Map, depth);
        let key = self.key();
        let value = self.expression(Kind::Integer, depth);
        format!("{{& {map} {key}: {value}}}")
      }
      4 => self.large_map(depth),
      5 => {
        let map = self.expression(Kind::Map, depth);
        let count = self.choose(41);
        let key = self.map_key("i");
        format!("(fold (range 0 {count}) {map} (fn (m i) (remove m {key})))")
      }
      6 => {
        let first = self.expression(Kind::Map, depth);
        let second = self.expression(Kind::Map, depth);
        format!("{{& {first} & {second}}}")
      }
      _ => {
        let map = self.expression(Kind::Map, depth);
        let key = self.key();
        let value = self.expression(Kind::Integer, depth);
        format!("(with {map} {key}: {value})")
      }
    }
  }

  fn map_key(&mut self, name: &str) -> String {
    match self.choose(8) {
      0 => name.into(),
      1 => format!("(* {name} 1.0)"),
      2 => format!("(* {name} 0.5)"),
      3 => format!("[{name} {{a: {name}}}]"),
      4 => format!("(mod {name} 20)"),
      5 => format!("(append (range 0 32) [{name}])"),
      6 => format!("(Point {name} y: [{name}])"),
      _ => format!("(string \"k\" {name})"),
    }
  }

  fn matching(&mut self, kind: Kind, depth: usize) -> String {
    let of = self.kind();

    let value = self.expression(of, depth);

    let count = self.choose(3) + 1;

    let arms = self.join(count, |this| this.arm(of, kind, depth));

    let otherwise = if self.choose(8) == 7 {
      String::new()
    } else {
      format!(" _ => {}", self.expression(kind, depth))
    };

    format!("(match {value} {arms}{otherwise})")
  }

  fn member(&mut self, depth: usize) -> String {
    let kind = self.pick(&[Kind::Point, Kind::Map]);

    let value = self.expression(kind, depth);

    let name = self.name();

    let field = match kind {
      Kind::Point => self.pick(&["x", "y"]),
      _ => self.key(),
    };

    format!("(let ({name} {value}) {name}.{field})")
  }

  fn name(&mut self) -> String {
    self.count += 1;

    if !self.variables.is_empty() && self.choose(8) == 7 {
      let index = self.choose(self.variables.len());

      let name = &self.variables[index].0;

      if name.starts_with('v') {
        return format!("{name}x{}", self.count);
      }
    }

    format!("v{}", self.count)
  }

  fn named_let(&mut self, kind: Kind, depth: usize) -> String {
    let (index, value) = (self.name(), self.name());

    let (kept, initial, inner) = self.variable(depth);

    let start = self.expression(kind, depth);

    let step = self.body(
      vec![
        (index.clone(), Kind::Integer),
        (kept.clone(), inner),
        (value.clone(), kind),
      ],
      kind,
      depth,
    );

    let count = self.choose(8);

    format!(
      "(let loop ({index} 0 {kept} {initial} {value} {start}) (if (>= {index} {count}) {value} (loop (+ {index} 1) {kept} {step})))"
    )
  }

  pub(crate) fn new(input: &'b mut Unstructured<'a>) -> Self {
    Self {
      count: 0,
      functions: Vec::new(),
      input,
      variables: Vec::new(),
    }
  }

  fn pattern(
    &mut self,
    kind: Kind,
    depth: usize,
    names: &mut Vec<(String, Kind)>,
  ) -> String {
    if depth == 0 || self.choose(4) == 0 {
      if self.choose(6) == 5 {
        return "_".into();
      }

      let name = self.name();

      names.push((name.clone(), kind));

      return name;
    }

    let depth = depth - 1;

    match kind {
      Kind::Boolean => self.pick(&["true", "false", "(or false true)"]).into(),
      Kind::Function => self.pattern(kind, 0, names),
      Kind::Integer => self
        .pick(&["0", "1", "(or 0 1)", "(or 1.0 2 3)", "-7", "0.5", "nil"])
        .into(),
      Kind::List => match self.choose(5) {
        0 => "[]".into(),
        1 => {
          let first = self.pattern(Kind::Integer, depth, names);
          let rest = self.pattern(Kind::List, depth, names);
          format!("[{first} & {rest}]")
        }
        2 => {
          let first = self.pattern(Kind::Integer, depth, names);
          let second = self.pattern(Kind::Integer, depth, names);
          format!("[{first} {second}]")
        }
        3 => {
          let first = self.pattern(Kind::Integer, depth, names);
          let second = self.pattern(Kind::Integer, depth, names);
          let rest = self.pattern(Kind::List, depth, names);
          format!("[{first} {second} & {rest}]")
        }
        _ => format!("[{}]", self.pattern(Kind::Integer, depth, names)),
      },
      Kind::Map => {
        let first = self.pattern(Kind::Integer, depth, names);

        if self.choose(2) == 0 {
          format!("{{{}: {first}}}", self.key())
        } else {
          let second = self.pattern(Kind::Integer, depth, names);
          format!("{{b: {first} a: {second}}}")
        }
      }
      Kind::Point => {
        let x = self.pattern(Kind::Integer, depth, names);

        if self.choose(2) == 0 {
          format!("(Point {x})")
        } else {
          let y = self.pattern(Kind::Integer, depth, names);
          format!("(Point {x} y: {y})")
        }
      }
      Kind::String => self
        .pick(&[r#""""#, r#""foo""#, r#"(or "ō" "foo")"#])
        .into(),
    }
  }

  fn pick<T: Copy>(&mut self, items: &[T]) -> T {
    items[self.choose(items.len())]
  }

  fn point(&mut self, depth: usize) -> String {
    let value = self.expression(Kind::Integer, depth);

    match self.choose(3) {
      0 => format!("(Point {value})"),
      1 => {
        let other = self.expression(Kind::Integer, depth);
        format!("(Point {value} y: {other})")
      }
      _ => {
        let point = self.expression(Kind::Point, depth);
        let field = self.pick(&["x", "y"]);
        format!("(with {point} {field}: {value})")
      }
    }
  }

  pub(crate) fn program(mut self) -> String {
    let mut source = String::from("(struct Point x y: 0)\n");

    for _ in 0..=self.choose(Self::STATEMENTS) {
      source.push_str(&self.top_level());
      source.push('\n');
    }

    let names = Self::list_names(&self.variables);

    let kind = self.kind();

    let value = self.expression(kind, Self::DEPTH);

    source + &format!("(print [{names}])\n{value}\n")
  }

  fn recovery(&mut self, kind: Kind, depth: usize) -> String {
    let body = self.expression(kind, depth);

    let attempt = match self.choose(3) {
      0 => format!("(+ 0 {})", self.expression(Kind::Integer, depth)),
      1 => self.statement(depth),
      _ => {
        let raised = self.kind();
        let test = self.expression(Kind::Boolean, depth);
        let value = self.expression(raised, depth);
        format!("(when {test} (raise {value}))")
      }
    };

    let arm = if self.choose(3) == 0 {
      String::new()
    } else {
      let raised = self.kind();
      format!(" {}", self.arm(raised, kind, depth))
    };

    let caught = self.body(vec![("message".into(), Kind::String)], kind, depth);

    let cleanup = if self.choose(2) == 0 {
      String::new()
    } else {
      format!(" (finally {})", self.statement(depth))
    };

    format!(
      "(try {attempt} {body} (catch{arm} (Error message) => {caught}){cleanup})"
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

  fn scoped<T>(
    &mut self,
    names: Vec<(String, Kind)>,
    f: impl FnOnce(&mut Self) -> T,
  ) -> T {
    let count = self.variables.len();

    self.variables.extend(names);

    let value = f(self);

    self.variables.truncate(count);

    value
  }

  fn shown(&mut self, value: &str) -> String {
    if self.choose(16) == 15 {
      format!("(print {value})")
    } else {
      format!("(print (try {value} (catch raised => [\"raised\" raised])))")
    }
  }

  fn statement(&mut self, depth: usize) -> String {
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

  fn string(&mut self, depth: usize) -> String {
    match self.choose(9) {
      0 => {
        let kind = self.kind();
        let value = self.expression(kind, depth);
        format!("\"a{{(begin {value})}}b\"")
      }
      1 => {
        let kind = self.kind();
        self.call("string", &[kind, Kind::String], depth)
      }
      2 => {
        let map = self.expression(Kind::Map, depth);
        let name = self.pick(&["entries", "keys"]);
        format!("(join ({name} {map}) \", \")")
      }
      3 => {
        let text = self.expression(Kind::String, depth);
        let start = self.choose(3);
        let end = self.choose(5);
        format!("(slice {text} {start} {end})")
      }
      4 => {
        let name = self.pick(&["lowercase", "trim", "uppercase"]);
        self.call(name, &[Kind::String], depth)
      }
      5 => {
        let name = self.pick(&["characters", "words"]);
        let list = self.call(name, &[Kind::String], depth);
        format!("(join {list} \"-\")")
      }
      6 => {
        let list = self.call("split", &[Kind::String, Kind::String], depth);
        format!("(string {list})")
      }
      7 => self.call(
        "replace",
        &[Kind::String, Kind::String, Kind::String],
        depth,
      ),
      _ => {
        let list = self.expression(Kind::List, depth);
        format!("(join {list} \"-\")")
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

  fn top_level(&mut self) -> String {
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

  fn user_call(&mut self, kind: Kind, depth: usize) -> String {
    let functions = self
      .functions
      .iter()
      .filter(|function| function.result == kind)
      .cloned()
      .collect::<Vec<Signature>>();

    if functions.is_empty() {
      return self.leaf(kind);
    }

    let index = self.choose(functions.len());

    self.call_to(functions[index].clone(), depth)
  }

  fn variable(&mut self, depth: usize) -> (String, String, Kind) {
    let kind = self.kind();

    let value = self.expression(kind, depth);

    (self.name(), value, kind)
  }

  fn with_call(&mut self, definition: &str) -> String {
    let function = self.functions.last().unwrap().clone();
    let call = self.call_to(function, 1);
    format!("{definition}\n{}", self.shown(&call))
  }
}
