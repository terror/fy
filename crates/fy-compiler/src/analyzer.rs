use super::*;

mod definitions;
mod forms;
mod macros;
mod names;
mod patterns;
mod quotes;
mod templates;

type Result<T = (), E = CompileError> = std::result::Result<T, E>;

type Import = ((Name, Span), Binding, SymbolKind);

type Names = Vec<(Name, Span)>;

pub(crate) struct Analyzer<'a, E: Environment> {
  budget: usize,
  defined: BTreeSet<GlobalId>,
  definitions: Vec<Definition>,
  depth: usize,
  environment: &'a mut E,
  errors: Vec<CompileError>,
  expansions: Vec<Expansion>,
  failures: Vec<(Span, E::Error)>,
  functions: Vec<Vec<Rc<Variable>>>,
  globals: BTreeMap<Name, SymbolId>,
  index: Index,
  namespace: Namespace,
  origin: Origin,
  pending: BTreeSet<Name>,
  runaway: bool,
  scope: Span,
  scopes: Vec<BTreeMap<Name, Rc<Variable>>>,
  tolerant: bool,
  transformers: Vec<Rc<Transformer>>,
}

impl<'a, E: Environment> Analyzer<'a, E> {
  const BUDGET: usize = 1 << 20;

  const MAX_DEPTH: usize = 256;

  pub(crate) fn analyze(
    mut self,
    module: &Module,
    locals: &[String],
  ) -> (Lambda, Analysis<E::Error>) {
    self.functions.push(Vec::new());

    let positional = self.locals(locals);

    let mut level = Level::Top(BTreeSet::new());

    let statements = self.unfold(
      Self::statements(module.data.iter().map(Cow::Borrowed).collect(), &[]),
      &mut level,
      &mut BTreeSet::new(),
    );

    let mut statements = if self.tolerant || self.failures.is_empty() {
      statements
    } else {
      Vec::new()
    };

    if let Level::Top(mut declared) = level {
      statements.retain(|Statement { datum, expansions }| {
        let result = self.expanding(expansions.clone(), |this| {
          this.declare(datum, &mut declared)
        });

        let Err(error) = result else {
          return true;
        };

        self.report(error);

        !matches!(self.core(datum), Some((CoreForm::Struct, _)))
      });
    }

    let mut expressions = Vec::new();

    for Statement { datum, expansions } in &statements {
      self.transformers.clear();

      let result = self.expanding(expansions.clone(), |this| {
        this.isolate(datum.span, |this| this.statement(datum))
      });

      match result {
        Ok(expression) => {
          self.record(datum, &expression);
          expressions.push(expression);
        }
        Err(error) => self.report(error),
      }
    }

    self
      .errors
      .sort_by_key(|error| (error.span.start, error.span.end));

    self.errors.dedup();

    self
      .index
      .occurrences
      .sort_by_key(|occurrence| (occurrence.span.start, occurrence.span.end));

    self.index.occurrences.dedup();

    for name in &self.namespace.exports {
      if let Some(symbol) = self.globals.get(name) {
        self.index.symbols[*symbol].exported = true;
      }
    }

    let span = Span::new(0, 0);

    let body = Expression {
      kind: ExpressionKind::Block {
        expressions,
        variables: Vec::new(),
      },
      span,
    };

    (
      Lambda {
        body: body.into(),
        captures: Vec::new(),
        labels: Vec::new(),
        name: String::new(),
        names: Vec::new(),
        positional,
        rest: None,
      },
      Analysis {
        defined: self.defined,
        definitions: self.definitions,
        errors: self.errors,
        failures: self.failures,
        index: self.index,
        namespace: self.namespace,
      },
    )
  }

  fn arguments(
    &mut self,
    data: &[Datum],
  ) -> Result<Vec<(Argument, Expression)>> {
    data
      .iter()
      .map(|datum| match &datum.kind {
        DatumKind::Pair { key, label, value } => {
          let Key::Symbol(name) = key else {
            return Self::fail(
              CompileErrorKind::Unexpected { text: ":" },
              *label,
            );
          };

          let value = self.label_value(name, *label, value.as_deref())?;

          Ok((Argument::Label(self.environment.intern(name)), value))
        }
        DatumKind::Spread(datum) => {
          Ok((Argument::Spread, self.expression(datum)))
        }
        _ => Ok((Argument::Positional, self.expression(datum))),
      })
      .collect()
  }

  fn call(&mut self, items: &[Datum]) -> Result<ExpressionKind> {
    let (function, arguments) = items.split_first().unwrap();

    if let DatumKind::Symbol(name) = &function.kind
      && let Some(operator) = Operator::from_name(&name.text)
      && (arguments.len() == 2 || arguments.len() > 2 && operator.is_variadic())
      && !arguments.iter().any(|datum| {
        matches!(datum.kind, DatumKind::Pair { .. } | DatumKind::Spread(_))
      })
      && self.is_builtin(name)
    {
      self.occurrence(name, function.span, false);

      return Ok(match arguments {
        [left, right] => ExpressionKind::Binary {
          left: self.expression(left).into(),
          operator,
          right: self.expression(right).into(),
        },
        _ => ExpressionKind::Fold {
          arguments: self.expressions(arguments),
          operator,
        },
      });
    }

    if let DatumKind::Symbol(name) = &function.kind
      && let Some(intrinsic) = Intrinsic::from_name(&name.text)
      && arguments.len() == intrinsic.arity()
      && !arguments.iter().any(|datum| {
        matches!(datum.kind, DatumKind::Pair { .. } | DatumKind::Spread(_))
      })
      && self.is_builtin(name)
    {
      self.occurrence(name, function.span, false);

      return Ok(ExpressionKind::Intrinsic {
        arguments: self.expressions(arguments),
        intrinsic,
      });
    }

    if let DatumKind::Path { fields, object } = &function.kind {
      let (object, fields) = self.path(object, fields, function.span)?;

      let Some((name, fields)) = fields.split_last() else {
        return Ok(ExpressionKind::Call {
          arguments: self.arguments(arguments)?,
          function: object.into(),
        });
      };

      let object = self.accesses(object, fields);

      return Ok(ExpressionKind::Invoke {
        arguments: self.arguments(arguments)?,
        name: self.environment.intern(name),
        object: object.into(),
      });
    }

    if matches!(function.kind, DatumKind::List(_) | DatumKind::Map(_)) {
      return Self::fail(CompileErrorKind::NotCallable, function.span);
    }

    Ok(ExpressionKind::Call {
      function: self.expression(function).into(),
      arguments: self.arguments(arguments)?,
    })
  }

  fn core<'d>(&self, datum: &'d Datum) -> Option<(CoreForm, &'d [Datum])> {
    let DatumKind::Form(items) = &datum.kind else {
      return None;
    };

    let (head, items) = items.split_first()?;

    let DatumKind::Symbol(name) = &head.kind else {
      return None;
    };

    let form = CoreForm::from_name(&name.text)?;

    self.lookup(name).is_none().then_some((form, items))
  }

  fn entries(
    &mut self,
    data: &[Datum],
    form: CoreForm,
  ) -> Result<Vec<(Option<Literal>, Expression)>> {
    data
      .iter()
      .map(|datum| match &datum.kind {
        DatumKind::Pair { key, label, value } => {
          let value = match key {
            Key::Symbol(name) => {
              self.label_value(name, *label, value.as_deref())?
            }
            _ => self.expression(value.as_deref().unwrap()),
          };

          Ok((Some(Self::key(key)), value))
        }
        DatumKind::Spread(datum) => Ok((None, self.expression(datum))),
        _ => Self::malformed(form, datum.span),
      })
      .collect()
  }

  fn error(kind: CompileErrorKind, span: Span) -> CompileError {
    CompileError::new(kind, span)
  }

  fn expression(&mut self, datum: &Datum) -> Expression {
    self.depth += 1;

    let kind = self
      .isolate(datum.span, |this| {
        if this.depth > Self::MAX_DEPTH {
          return Self::fail(CompileErrorKind::Nested, datum.span);
        }

        this.expression_kind(datum)
      })
      .unwrap_or_else(|error| {
        self.report(error);
        ExpressionKind::Constant(Literal::Nil)
      });

    self.depth -= 1;

    Expression {
      kind,
      span: datum.span,
    }
  }

  fn expression_kind(&mut self, datum: &Datum) -> Result<ExpressionKind> {
    let span = datum.span;

    let kind = match &datum.kind {
      DatumKind::Accessor(name) => ExpressionKind::Constant(Literal::Accessor(
        self.environment.intern(name),
      )),
      DatumKind::Arm { .. } => {
        return Self::fail(CompileErrorKind::Unexpected { text: "=>" }, span);
      }
      DatumKind::Boolean(value) => {
        ExpressionKind::Constant(Literal::Boolean(*value))
      }
      DatumKind::Ellipsis => {
        return Self::fail(CompileErrorKind::Unexpected { text: "..." }, span);
      }
      DatumKind::Float(value) => {
        ExpressionKind::Constant(Literal::Float(*value))
      }
      DatumKind::Form(items) => {
        if items.is_empty() {
          return Self::fail(CompileErrorKind::EmptyForm, span);
        }

        if let Some((form, items)) = self.core(datum) {
          self.core_form(form, items, span)?
        } else if let Some((expansion, datum)) = self.expand(datum)? {
          let expansions =
            self.expansions.iter().cloned().chain([expansion]).collect();

          self.expanding(expansions, |this| Ok(this.expression(&datum).kind))?
        } else {
          self.call(items)?
        }
      }
      DatumKind::Integer(value) => {
        ExpressionKind::Constant(Literal::Integer(*value))
      }
      DatumKind::List(items) => ExpressionKind::List(self.arguments(items)?),
      DatumKind::Map(items) => {
        let mut keys = Vec::new();

        for item in items {
          if let DatumKind::Pair { key, label, .. } = &item.kind {
            let literal = Self::key(key);

            if keys.contains(&literal) {
              return Self::fail(CompileErrorKind::DuplicateKey, *label);
            }

            keys.push(literal);
          }
        }

        ExpressionKind::Map(
          items
            .iter()
            .map(|item| {
              if matches!(
                item.kind,
                DatumKind::Pair { .. } | DatumKind::Spread(_)
              ) {
                self
                  .entries(slice::from_ref(item), CoreForm::With)
                  .map(|mut entries| entries.pop().unwrap())
              } else {
                Self::fail(CompileErrorKind::MapEntry, item.span)
              }
            })
            .collect::<Result<Vec<(Option<Literal>, Expression)>>>()?,
        )
      }
      DatumKind::Nil => ExpressionKind::Constant(Literal::Nil),
      DatumKind::Pair { .. } => {
        return Self::fail(CompileErrorKind::Unexpected { text: ":" }, span);
      }
      DatumKind::Path { fields, object } => {
        let (object, fields) = self.path(object, fields, span)?;

        self.accesses(object, fields).kind
      }
      DatumKind::Prefixed { datum, prefix } => match prefix {
        Prefix::Quasiquote => self.quasiquote(datum)?,
        Prefix::Quote => ExpressionKind::Constant(self.quote(datum)?),
        Prefix::Splice | Prefix::Unquote => {
          return Self::fail(
            CompileErrorKind::Unexpected {
              text: prefix.text(),
            },
            span,
          );
        }
      },
      DatumKind::Spread(_) => {
        return Self::fail(CompileErrorKind::Unexpected { text: "&" }, span);
      }
      DatumKind::String(segments) => match segments.as_slice() {
        [] => ExpressionKind::Constant(Literal::String(String::new())),
        [Segment::Text(text)] => {
          ExpressionKind::Constant(Literal::String(text.clone()))
        }
        segments => ExpressionKind::Interpolate(
          segments
            .iter()
            .map(|segment| match segment {
              Segment::Hole(datum) => self.expression(datum),
              Segment::Text(text) => Expression {
                kind: ExpressionKind::Constant(Literal::String(text.clone())),
                span,
              },
            })
            .collect::<Vec<Expression>>(),
        ),
      },
      DatumKind::Symbol(name) => {
        self.occurrence(name, span, false);
        self.symbol(name, span)?
      }
    };

    Ok(kind)
  }

  fn expressions(&mut self, data: &[Datum]) -> Vec<Expression> {
    data.iter().map(|datum| self.expression(datum)).collect()
  }

  fn fail<T>(kind: CompileErrorKind, span: Span) -> Result<T> {
    Err(Self::error(kind, span))
  }

  fn is_capitalized(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_uppercase())
  }

  fn isolate<T>(
    &mut self,
    scope: Span,
    f: impl FnOnce(&mut Self) -> Result<T>,
  ) -> Result<T> {
    let functions = self.functions.len();

    let scopes = self.scopes.len();

    let outer = mem::replace(&mut self.scope, scope);

    let result = grow(|| f(self));

    self.functions.truncate(functions);
    self.scopes.truncate(scopes);
    self.scope = outer;

    result
  }

  fn label_value(
    &mut self,
    name: &str,
    label: Span,
    value: Option<&Datum>,
  ) -> Result<Expression> {
    if let Some(value) = value {
      Ok(self.expression(value))
    } else {
      let name = Name::from(name);

      self.occurrence(&name, label, true);

      Ok(Expression {
        kind: self.symbol(&name, label)?,
        span: label,
      })
    }
  }

  fn locals(&mut self, names: &[String]) -> Vec<Pattern> {
    let function = self.functions.len() - 1;

    let variables = names
      .iter()
      .map(|name| {
        let variable =
          Variable::new(self.environment.intern(name), function, false);

        variable.defined.set(true);

        (Name::from(name.as_str()), variable)
      })
      .collect::<Vec<(Name, Rc<Variable>)>>();

    let patterns = variables
      .iter()
      .map(|(_, variable)| Pattern::Variable(variable.clone()))
      .collect();

    self.scopes.push(variables.into_iter().collect());

    patterns
  }

  fn malformed<T>(form: CoreForm, span: Span) -> Result<T> {
    Self::fail(
      CompileErrorKind::Malformed {
        usage: form.usage(),
      },
      span,
    )
  }

  pub(crate) fn new(
    environment: &'a mut E,
    namespace: Namespace,
    origin: Origin,
    tolerant: bool,
  ) -> Self {
    Self {
      budget: Self::BUDGET,
      defined: BTreeSet::new(),
      definitions: Vec::new(),
      depth: 0,
      environment,
      errors: Vec::new(),
      expansions: Vec::new(),
      failures: Vec::new(),
      functions: Vec::new(),
      globals: BTreeMap::new(),
      index: Index::default(),
      namespace,
      origin,
      pending: BTreeSet::new(),
      runaway: false,
      scope: Span::default(),
      scopes: Vec::new(),
      tolerant,
      transformers: Vec::new(),
    }
  }

  fn nil(span: Span) -> Expression {
    Expression {
      kind: ExpressionKind::Constant(Literal::Nil),
      span,
    }
  }

  fn scoped<T>(
    &mut self,
    variables: BTreeMap<Name, Rc<Variable>>,
    f: impl FnOnce(&mut Self) -> Result<T>,
  ) -> Result<T> {
    self.isolate(self.scope, |this| {
      this.scopes.push(variables);
      f(this)
    })
  }

  fn statement(&mut self, datum: &Datum) -> Result<Expression> {
    let span = datum.span;

    let kind = match self.core(datum) {
      Some((CoreForm::Define, items)) => self.define(items, false, span)?,
      Some((CoreForm::DefineOnce, items)) => self.define(items, true, span)?,
      Some((CoreForm::Export, items)) => self.export(items)?,
      Some((CoreForm::Import, _)) => ExpressionKind::Constant(Literal::Nil),
      Some((CoreForm::Macro, items)) => {
        self.templates(items);
        ExpressionKind::Constant(Literal::Nil)
      }
      Some((CoreForm::Struct, items)) => {
        self.structure_definition(items, span)?
      }
      _ => return Ok(self.expression(datum)),
    };

    Ok(Expression { kind, span })
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn errors() {
    #[track_caller]
    fn case(source: &str, text: &str, message: &str) {
      let module = fy_syntax::parse("foo", source).unwrap();

      let script = Rc::new(Script {
        name: "foo".into(),
        origin: Origin::Main,
        text: source.into(),
      });

      let Err(Failure::Compile(errors)) = compile(
        &script,
        &module,
        Namespace::default(),
        &[],
        &mut TestEnvironment::default(),
      ) else {
        panic!("{source} compiled");
      };

      assert_eq!(
        errors
          .iter()
          .map(|error| (error.span.text(source), error.kind.to_string()))
          .collect::<Vec<(&str, String)>>(),
        [(text, message.replace('~', "`"))]
      );
    }

    case("(+ x 1)", "x", "~x~ is not defined");
    case(
      "(let (foobar 1) foobra)",
      "foobra",
      "~foobra~ is not defined, did you mean ~foobar~?",
    );
    case(
      "(struct Foo barbar) (fn ((Foo barbra: 1)) 1)",
      "barbra:",
      "~Foo~ has no field ~barbra~, did you mean ~barbar~?",
    );
    case(
      "app",
      "app",
      "~app~ is lent by the host, import it with ~(import host/app)~",
    );
    case("(if 1 2)", "(if 1 2)", "expected ~(if test then else)~");
    case("if", "if", "expected ~(if test then else)~");
    case(
      "(cond 1 => 2)",
      "1 => 2",
      "expected ~(cond test => result ... else => result)~",
    );
    case(
      "(let (x) 1)",
      "x",
      "expected ~(let (name value ...) body ...)~",
    );
    case("(define x 1) (define x 2)", "x", "~x~ is already defined");
    case("(fn (x [x]) 1)", "x", "~x~ is already defined");
    case(
      "(define Foo 1)",
      "Foo",
      "only structs can have capitalized names",
    );
    case("(struct foo)", "foo", "struct names must be capitalized");
    case("(struct Foo a a)", "a", "~a~ is already defined");
    case(
      "(struct Foo Bar)",
      "Bar",
      "only structs can have capitalized names",
    );
    case("(struct Foo _)", "_", "~_~ can't be used as a name");
    case(
      "(struct Foo a) (fn ((Foo a b)) 1)",
      "(Foo a b)",
      "~Foo~ has 1 field, found 2",
    );
    case(
      "(struct Foo a) (fn ((Foo b: 1)) 1)",
      "b:",
      "~Foo~ has no field ~b~",
    );
    case(
      "(struct Foo a) (fn (Foo) 1)",
      "Foo",
      "match its fields with ~(Foo ...)~",
    );
    case(
      "(fn () (struct Foo))",
      "(struct Foo)",
      "~struct~ can only be used at the top of a file",
    );
    case(
      "(+ 1 (define x 1))",
      "(define x 1)",
      "~define~ can only be used at the top of a file or body",
    );
    case(
      "(struct Foo a) (struct Foo a b)",
      "Foo",
      "~Foo~ is already defined",
    );
    case(
      "(macro (f))",
      "(macro (f))",
      "expected ~(macro (name pattern ...) body ...)~",
    );
    case(
      "(macro (F) 1)",
      "F",
      "only structs can have capitalized names",
    );
    case("(macro (else) 1)", "else", "~else~ can't be used as a name");
    case(
      "(macro f (g) => 1)",
      "(g) => 1",
      "expected ~(macro (name pattern ...) body ...)~",
    );
    case(
      "(macro (f) 1) (define (f) 1)",
      "f",
      "~f~ is already defined",
    );
    case("(macro (f a a) 1)", "a", "~a~ is already defined");
    case("(macro (f ...) 1)", "...", "~...~ can't be used here");
    case(
      "(macro (f a ... b ...) 1)",
      "...",
      "only one ~...~ is allowed here",
    );
    case(
      "(macro (f a ...) a)",
      "a",
      "~a~ can match several values, follow it with ~...~",
    );
    case("(macro (f) ,1)", ",1", "code can't run in a macro yet");
    case(
      "(macro (f) 1) f",
      "f",
      "~f~ is a macro and can't be used as a value",
    );
    case(
      "(fn () (macro (f) 1))",
      "(macro (f) 1)",
      "~macro~ can only be used at the top of a file",
    );
    case("(macro (f a) 1) (f)", "(f)", "expected ~(f a)~");
    case(
      "(macro f (f) => 1 (f [a]) => a) (f 1)",
      "(f 1)",
      "expected ~(f)~ or ~(f [a])~",
    );
    case("(macro (f) (f)) (f)", "(f)", "macros expand too deeply");
    case("(macro (f) (f) (f)) (f)", "(f)", "macros expand too deeply");
    case(
      "(macro (f) [(f) (f)]) (f)",
      "(f)",
      "macros expand too deeply",
    );
    case(
      "(macro (f a) (f [a])) (f 1)",
      "(f 1)",
      "macros expand too deeply",
    );
    case(
      "(macro (f a) (f (a a))) (f 1)",
      "(f 1)",
      "macros expand to too much code",
    );
    case(
      "(macro (f a ... & [b ...]) [[a b] ...]) (f 1 & [2 3])",
      "(f 1 & [2 3])",
      "values repeated together must have the same length",
    );
    case(
      "(fn ([a & b c]) 1)",
      "& b",
      "~&~ must come last in a pattern",
    );
    case(
      "(fn ((or a b)) 1)",
      "(or a b)",
      "patterns inside ~or~ must bind the same names",
    );
    case("(fn (a: b) 1)", "b", "~b~ is not defined");
    case(
      "(fn (a: 1 b) 1)",
      "b",
      "parameters go in order: names, ~& rest~, then labels",
    );
    case("(fn (else) 1)", "else", "~else~ can't be used as a name");
    case("(set! + 1)", "+", "~+~ can't be assigned");
    for (source, text) in [
      ("(fn (a: a) 1)", "a"),
      ("(fn (a: b b: 1) 1)", "b"),
      ("(fn (a: (fn () b) b: 1) 1)", "b"),
      ("(fn ((when a b) b) 1)", "b"),
      ("(struct Foo a: b b: 1)", "b"),
      ("(match [1] [(when a b) b] => 1)", "b"),
      ("(match 1 (or [a b] [(when a b) b]) => 1)", "b"),
      ("(let ([(when a b) b] 1) 1)", "b"),
      ("(for ([(when a b) b] []) 1)", "b"),
      ("(define [(when a b) b] 1)", "b"),
      ("(fn () (define [(when a b) b] 1) 1)", "b"),
    ] {
      case(
        source,
        text,
        &format!("~{text}~ is used before its definition"),
      );
    }
    case("{a: 1 a: 2}", "a:", "map has this key more than once");
    case("([1] 2)", "[1]", "lists and maps can't be called");
    case("()", "()", "~()~ has nothing to call");
    case("(export x)", "x", "~x~ is not defined");
    case(
      "(import foo bar)",
      "bar",
      "expected ~(import path/name as: name only: [name ...])~",
    );
  }

  #[test]
  fn index() {
    #[track_caller]
    fn case(source: &str, expected: &[(&str, SymbolKind, &[usize])]) {
      let module = fy_syntax::parse("foo", source).unwrap();

      let index =
        analyze(&module, Origin::Main, &mut TestEnvironment::default()).index;

      assert_eq!(
        index
          .symbols
          .entries()
          .map(|(id, symbol)| {
            let spans = index
              .occurrences
              .iter()
              .filter(|occurrence| occurrence.referent == Referent::Symbol(id))
              .map(|occurrence| occurrence.span)
              .inspect(|span| assert_eq!(span.text(source), symbol.name))
              .map(|span| span.start)
              .collect::<Vec<usize>>();

            (symbol.name.as_str(), symbol.kind.clone(), spans)
          })
          .collect::<Vec<(&str, SymbolKind, Vec<usize>)>>(),
        expected
          .iter()
          .map(|(name, kind, spans)| (*name, kind.clone(), spans.to_vec()))
          .collect::<Vec<(&str, SymbolKind, Vec<usize>)>>(),
        "{source}"
      );
    }

    case(
      "(define (f x) (+ x bar)) (f 1)",
      &[
        ("f", SymbolKind::Function, &[26]),
        ("x", SymbolKind::Variable, &[11, 17]),
      ],
    );
    case(
      "(let (x 1) (let (x x) x))",
      &[
        ("x", SymbolKind::Variable, &[6, 19]),
        ("x", SymbolKind::Variable, &[17, 22]),
      ],
    );
    case(
      "(define [a] [1]) (set! a a)",
      &[("a", SymbolKind::Variable, &[9, 23, 25])],
    );
    case(
      "(struct Foo a) (Foo? Foo)",
      &[
        ("Foo", SymbolKind::Structure, &[16, 21]),
        ("a", SymbolKind::Field, &[12]),
      ],
    );
    case(
      "(import foo) foo.bar",
      &[("foo", SymbolKind::Module { path: "foo".into() }, &[13])],
    );
    case(
      "(define (f) 1) (macro (m a) (let (f f b (f a)) \"{f}{(a f:)}\"))",
      &[
        ("m", SymbolKind::Macro, &[]),
        ("f", SymbolKind::Function, &[36]),
      ],
    );
    case(
      "(fn (a b: 1) (a b:))",
      &[
        ("a", SymbolKind::Variable, &[5, 14]),
        ("b", SymbolKind::Label, &[16]),
      ],
    );
  }

  #[test]
  fn templates() {
    #[track_caller]
    fn case(template: &str, expected: &str) {
      let source =
        format!("(define f 1) (struct Foo x) (macro (m a b ...) {template})");

      let module = fy_syntax::parse("foo", &source).unwrap();

      let index =
        analyze(&module, Origin::Main, &mut TestEnvironment::default()).index;

      let start = source.find(template).unwrap();

      let marks = (start..start + template.len())
        .map(|offset| {
          if index
            .occurrences
            .iter()
            .any(|occurrence| occurrence.span.start == offset)
          {
            '^'
          } else {
            ' '
          }
        })
        .collect::<String>();

      assert_eq!(marks.trim_end(), expected, "{template}");
    }

    case("(f [f {x: f f:} & f] f.x)", " ^  ^     ^ ^     ^  ^");
    case("a b ... f", "        ^");
    case("(let (x f f f) f)", "        ^   ^");
    case("(let (a f b ...) f)", "        ^        ^");
    case("(let f (x f) f)", "");
    case("(let x (x f) f)", "          ^  ^");
    case("(for (x f) f)", "        ^  ^");
    case("(fn (x y: f) f)", "          ^  ^");
    case("(fn (f x: f) f)", "");
    case("(match f f => f _ => f)", "       ^             ^");
    case(
      "(match f (when (Foo x) (= x f)) => f)",
      "       ^        ^           ^      ^",
    );
    case(
      "(try f (catch (or f [f]) => f x => f) (finally f))",
      "     ^                             ^           ^",
    );
    case("(define (x f) f) (x f)", "                    ^");
    case("(when f (define f 1) f)", "      ^");
    case("(define f 1) f", "");
    case("'f `(f ,f ,@f) (quote f)", "        ^   ^");
    case("\"f{f}\"", "   ^");
    case("(: f f) (. f f)", "     ^     ^");
    case(
      "(macro (x f) f) (macro (x) f)",
      "                           ^",
    );
    case("(struct Bar f y: f)", "                 ^");
  }

  #[test]
  fn recovery() {
    let module = fy_syntax::parse("foo", "(fn (x) (+ a (if x)) x b)").unwrap();

    assert_eq!(
      analyze(&module, Origin::Main, &mut TestEnvironment::default())
        .errors
        .into_iter()
        .map(|error| error.kind.to_string())
        .collect::<Vec<String>>(),
      [
        "`a` is not defined",
        "expected `(if test then else)`",
        "`b` is not defined",
      ]
    );
  }
}
