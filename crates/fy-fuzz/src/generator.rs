use super::*;

pub(crate) struct Generator<'a, 'b> {
  count: usize,
  functions: Vec<(String, Vec<Kind>, Option<Kind>, Kind)>,
  input: &'b mut Unstructured<'a>,
  variables: Vec<(String, Kind)>,
}

impl<'a, 'b> Generator<'a, 'b> {
  const DEPTH: usize = 5;
  const KEYS: [&'static str; 3] = ["a", "b", "c"];
  const STATEMENTS: usize = 12;

  fn arm_body(
    &mut self,
    names: &[(&str, Kind)],
    kind: Kind,
    depth: usize,
  ) -> String {
    let count = self.variables.len();

    self.variables.extend(
      names
        .iter()
        .map(|(name, kind)| ((*name).to_string(), *kind)),
    );

    let body = self.expression(kind, depth);

    self.variables.truncate(count);

    body
  }

  fn boolean(&mut self, depth: usize) -> String {
    match self.choose(9) {
      7 => {
        let map = self.expression(Kind::Map, depth);
        let index = self.choose(41).to_string();
        let key = self.map_key(&index);
        format!("(contains? {map} {key})")
      }
      0 => ["false", "true"][self.choose(2)].into(),
      1 => {
        let operator = ["<", "<=", ">", ">="][self.choose(4)];

        let kind = [Kind::Integer, Kind::String][self.choose(2)];

        self.call(operator, &[kind, kind], depth)
      }
      2 => {
        let kind = Kind::ALL[self.choose(Kind::ALL.len())];
        self.call("=", &[kind, kind], depth)
      }
      3 => {
        let kind = Kind::ALL[self.choose(Kind::ALL.len())];
        self.call("not", &[kind], depth)
      }
      4 => self.call("and", &[Kind::Boolean, Kind::Boolean], depth),
      5 => self.call("or", &[Kind::Boolean, Kind::Boolean], depth),
      6 => self.call("contains?", &[Kind::List, Kind::Integer], depth),
      _ => self.call("empty?", &[Kind::List], depth),
    }
  }

  fn call(&mut self, name: &str, kinds: &[Kind], depth: usize) -> String {
    let arguments = kinds
      .iter()
      .map(|kind| self.expression(*kind, depth))
      .collect::<Vec<String>>()
      .join(" ");

    if arguments.is_empty() {
      format!("({name})")
    } else {
      format!("({name} {arguments})")
    }
  }

  fn choose(&mut self, count: usize) -> usize {
    self.input.int_in_range(0..=count - 1).unwrap()
  }

  fn expression(&mut self, kind: Kind, depth: usize) -> String {
    let kind = if self.choose(60) == 59 {
      Kind::ALL[self.choose(Kind::ALL.len())]
    } else {
      kind
    };

    if depth == 0 {
      return self.leaf(kind);
    }

    let depth = depth - 1;

    match self.choose(16) {
      0..=2 => self.leaf(kind),
      3 => {
        let test = self.expression(Kind::Boolean, depth);
        let then = self.expression(kind, depth);
        let otherwise = self.expression(kind, depth);
        format!("(if {test} {then} {otherwise})")
      }
      4 => {
        let (name, value, inner) = self.variable(depth);
        let body = self.arm_body(&[(&name, inner)], kind, depth);
        format!("(let ({name} {value}) {body})")
      }
      5 => self.user_call(kind, depth),
      6 => {
        let first = self.expression(Kind::Integer, depth);

        let body = self.expression(kind, depth);

        let caught = self.arm_body(&[("message", Kind::String)], kind, depth);

        if self.choose(2) == 0 {
          format!(
            "(try (+ 0 {first}) {body} (catch (Error message) => {caught}))"
          )
        } else {
          let cleanup = self.statement(depth);

          format!(
            "(try (+ 0 {first}) {body} (catch (Error message) => {caught}) (finally {cleanup}))"
          )
        }
      }
      7 => {
        let list = self.expression(Kind::List, depth);

        let empty = self.expression(kind, depth);

        let (first, rest) = (self.name(), self.name());

        let body = self.arm_body(
          &[(&first, Kind::Integer), (&rest, Kind::List)],
          kind,
          depth,
        );

        format!("(match {list} [] => {empty} [{first} & {rest}] => {body})")
      }
      8 => {
        let effect = self.statement(depth);
        let body = self.expression(kind, depth);
        format!("(begin {effect} {body})")
      }
      9 => {
        let (index, value) = (self.name(), self.name());

        let (kept, initial, inner) = self.variable(depth);

        let start = self.expression(kind, depth);

        let step = self.arm_body(
          &[(&index, Kind::Integer), (&kept, inner), (&value, kind)],
          kind,
          depth,
        );

        let count = self.choose(4);

        format!(
          "(let loop ({index} 0 {kept} {initial} {value} {start}) (if (>= {index} {count}) {value} (loop (+ {index} 1) {kept} {step})))"
        )
      }
      10 => {
        let value = self.expression(Kind::Integer, depth);
        let low = self.expression(kind, depth);
        let name = self.name();
        let guard =
          self.arm_body(&[(&name, Kind::Integer)], Kind::Boolean, depth);
        let guarded = self.arm_body(&[(&name, Kind::Integer)], kind, depth);
        let other = self.expression(kind, depth);

        format!(
          "(match {value} (or 0 1) => {low} (when {name} {guard}) => {guarded} _ => {other})"
        )
      }
      _ => match kind {
        Kind::Boolean => self.boolean(depth),
        Kind::Integer => self.integer(depth),
        Kind::List => self.list(depth),
        Kind::Map => self.map(depth),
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
    let parameters = parameters
      .iter()
      .map(|kind| (self.name(), *kind))
      .collect::<Vec<(String, Kind)>>();

    let names = parameters
      .iter()
      .map(|(name, _)| name.as_str())
      .collect::<Vec<&str>>()
      .join(" ");

    let count = self.variables.len();

    self.variables.extend(parameters);

    let body = self.expression(result, depth);

    self.variables.truncate(count);

    format!("(fn ({names}) {body})")
  }

  fn integer(&mut self, depth: usize) -> String {
    match self.choose(13) {
      10 => self.call("length", &[Kind::Map], depth),
      11 => {
        let name = ["*", "+", "-"][self.choose(3)];
        let count = self.choose(3) + 3;
        self.call(name, &vec![Kind::Integer; count], depth)
      }
      0 => self.call("+", &[Kind::Integer, Kind::Integer], depth),
      1 => self.call("-", &[Kind::Integer, Kind::Integer], depth),
      2 => self.call("*", &[Kind::Integer, Kind::Integer], depth),
      3 => self.call("div", &[Kind::Integer, Kind::Integer], depth),
      4 => self.call("mod", &[Kind::Integer, Kind::Integer], depth),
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
      _ => {
        let map = self.expression(Kind::Map, depth);
        let key = self.key();
        format!("(get {map} \"{key}\")")
      }
    }
  }

  fn key(&mut self) -> &'static str {
    Self::KEYS[self.choose(Self::KEYS.len())]
  }

  fn leaf(&mut self, kind: Kind) -> String {
    let names = self
      .variables
      .iter()
      .rev()
      .filter(|(_, other)| *other == kind)
      .map(|(name, _)| name.clone())
      .collect::<Vec<String>>();

    if !names.is_empty() && self.choose(4) > 0 {
      return names[self.choose(names.len())].clone();
    }

    match kind {
      Kind::Boolean => ["false", "true"][self.choose(2)].into(),
      Kind::Integer => [
        "0",
        "1",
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
      ][self.choose(14)]
      .into(),
      Kind::List => {
        ["[]", "[1]", "[1 2 3]", "[3 1 2 1]"][self.choose(4)].into()
      }
      Kind::Map => ["{}", "{a: 1}", "{b: 2 a: 3}"][self.choose(3)].into(),
      Kind::String => {
        [r#""""#, r#""foo""#, r#""ō""#, r#""\{\"\n""#][self.choose(4)].into()
      }
    }
  }

  fn list(&mut self, depth: usize) -> String {
    match self.choose(12) {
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
        let name = ["take", "drop"][self.choose(2)];
        format!("({name} {list} {count})")
      }
      10 => {
        let end = self.choose(5);
        format!("(range 0 {end})")
      }
      _ => self.call("values", &[Kind::Map], depth),
    }
  }

  fn map(&mut self, depth: usize) -> String {
    match self.choose(8) {
      5 => {
        let map = self.expression(Kind::Map, depth);
        let count = self.choose(41);
        let key = self.map_key("i");
        format!("(fold (range 0 {count}) {map} (fn (m i) (put m {key} i)))")
      }
      6 => {
        let map = self.expression(Kind::Map, depth);
        let count = self.choose(41);
        let key = self.map_key("i");
        format!("(fold (range 0 {count}) {map} (fn (m i) (remove m {key})))")
      }
      7 => {
        let first = self.expression(Kind::Map, depth);
        let second = self.expression(Kind::Map, depth);
        format!("{{& {first} & {second}}}")
      }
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
      _ => {
        let map = self.expression(Kind::Map, depth);
        let key = self.key();
        let value = self.expression(Kind::Integer, depth);
        format!("(with {map} {key}: {value})")
      }
    }
  }

  fn map_key(&mut self, name: &str) -> String {
    match self.choose(7) {
      0 => name.into(),
      1 => format!("(* {name} 1.0)"),
      2 => format!("(* {name} 0.5)"),
      3 => format!("[{name} {{a: {name}}}]"),
      4 => format!("(mod {name} 7)"),
      5 => format!("(append (range 0 32) [{name}])"),
      _ => format!("(string \"k\" {name})"),
    }
  }

  fn name(&mut self) -> String {
    if !self.variables.is_empty() && self.choose(8) == 7 {
      let index = self.choose(self.variables.len());

      let name = self.variables[index].0.clone();

      if name != "message" && name.starts_with('v') {
        self.count += 1;
        return format!("{name}x{}", self.count);
      }
    }

    self.count += 1;

    format!("v{}", self.count)
  }

  pub(crate) fn new(input: &'b mut Unstructured<'a>) -> Self {
    Self {
      count: 0,
      functions: Vec::new(),
      input,
      variables: Vec::new(),
    }
  }

  pub(crate) fn program(mut self) -> String {
    let mut source = String::new();

    for _ in 0..=self.choose(Self::STATEMENTS) {
      let statement = match self.choose(4) {
        0 => {
          let kind = Kind::ALL[self.choose(Kind::ALL.len())];
          let value = self.expression(kind, Self::DEPTH);
          format!("(print {value})")
        }
        1 => {
          let (name, value, kind) = self.variable(Self::DEPTH);
          self.variables.push((name.clone(), kind));
          format!("(define {name} {value})")
        }
        2 => self.top_function(),
        _ => self.statement(Self::DEPTH),
      };

      source.push_str(&statement);
      source.push('\n');
    }

    let kind = Kind::ALL[self.choose(Kind::ALL.len())];

    source.push_str(&self.expression(kind, Self::DEPTH));

    source.push('\n');

    source
  }

  fn statement(&mut self, depth: usize) -> String {
    let depth = depth.saturating_sub(1);

    match self.choose(4) {
      1 if !self.variables.is_empty() => {
        let index = self.choose(self.variables.len());

        let (name, kind) = self.variables[index].clone();

        let value = self.expression(kind, depth);

        format!("(set! {name} {value})")
      }
      2 => {
        let list = self.expression(Kind::List, depth);
        let name = self.name();
        let body =
          self.arm_body(&[(&name, Kind::Integer)], Kind::String, depth);
        format!("(for ({name} {list}) (print {body}))")
      }
      3 => {
        let test = self.expression(Kind::Boolean, depth);
        let value = self.expression(Kind::Integer, depth);
        let name = ["when", "unless"][self.choose(2)];
        format!("({name} {test} (print {value}))")
      }
      _ => {
        let kind = Kind::ALL[self.choose(Kind::ALL.len())];
        self.call("print", &[kind], depth)
      }
    }
  }

  fn string(&mut self, depth: usize) -> String {
    match self.choose(3) {
      0 => {
        let kind = Kind::ALL[self.choose(Kind::ALL.len())];
        let value = self.expression(kind, depth);
        format!("\"a{{(begin {value})}}b\"")
      }
      1 => {
        let kind = Kind::ALL[self.choose(Kind::ALL.len())];
        self.call("string", &[kind, Kind::String], depth)
      }
      _ => {
        let list = self.expression(Kind::List, depth);
        format!("(join {list} \"-\")")
      }
    }
  }

  fn top_function(&mut self) -> String {
    let name = format!("f{}", self.functions.len());

    let kinds = (0..self.choose(4))
      .map(|_| Kind::ALL[self.choose(Kind::ALL.len())])
      .collect::<Vec<Kind>>();

    let result = Kind::ALL[self.choose(Kind::ALL.len())];

    let count = self.variables.len();

    let mut parameters = String::new();

    for kind in &kinds {
      let parameter = self.name();
      parameters.push(' ');
      parameters.push_str(&parameter);
      self.variables.push((parameter, *kind));
    }

    let label = if self.choose(3) == 2 {
      let kind = Kind::ALL[self.choose(Kind::ALL.len())];
      let default = self.expression(kind, 1);
      parameters.push_str(" label: ");
      parameters.push_str(&default);
      self.variables.push(("label".into(), kind));
      Some(kind)
    } else {
      None
    };

    let (local, value, kind) = self.variable(Self::DEPTH - 1);

    self.variables.push((local.clone(), kind));

    let effect = self.statement(2);

    let body = self.expression(result, Self::DEPTH - 1);

    self.variables.truncate(count);

    self.functions.push((name.clone(), kinds, label, result));

    format!(
      "(define ({name}{parameters}) (define {local} {value}) {effect} {body})"
    )
  }

  fn user_call(&mut self, kind: Kind, depth: usize) -> String {
    let functions = self
      .functions
      .iter()
      .filter(|(_, _, _, result)| *result == kind)
      .cloned()
      .collect::<Vec<(String, Vec<Kind>, Option<Kind>, Kind)>>();

    if functions.is_empty() {
      return self.leaf(kind);
    }

    let (name, kinds, label, _) =
      functions[self.choose(functions.len())].clone();

    let call = self.call(&name, &kinds, depth);

    match label {
      Some(kind) if self.choose(2) == 1 => {
        let value = self.expression(kind, depth);
        format!("{} label: {value})", &call[..call.len() - 1])
      }
      _ => call,
    }
  }

  fn variable(&mut self, depth: usize) -> (String, String, Kind) {
    let kind = Kind::ALL[self.choose(Kind::ALL.len())];

    let value = self.expression(kind, depth);

    (self.name(), value, kind)
  }
}
