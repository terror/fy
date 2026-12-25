use super::*;

struct Native<'a> {
  vm: &'a mut Vm,
}

impl Host for Native<'_> {
  type Value = Value;

  fn leaf(
    &mut self,
    prototype: PrototypeId,
    address: Address,
    window: &[u64],
    [left, right]: [u64; 2],
  ) -> Option<u64> {
    let instruction = self.vm.prototypes[prototype].code[address];

    self
      .vm
      .try_leaf(
        instruction,
        bytemuck::cast_slice(window),
        Value::from_bits(left),
        Value::from_bits(right),
      )
      .map(Value::bits)
  }

  fn registers(&mut self) -> Registers<'_, Value> {
    let (base, heap) = self.vm.heap.words();

    Registers {
      base,
      constants: self.vm.constants.iter().as_slice(),
      frames: &mut self.vm.frames,
      frames_limit: Vm::MAX_FRAMES,
      globals: self.vm.globals.iter_mut().into_slice(),
      heap,
      roots: &mut self.vm.roots,
      roots_limit: Vm::MAX_ROOTS,
    }
  }
}

impl Vm {
  pub(super) fn compiles(&self) -> bool {
    self.tier.is_enabled() && !self.metered
  }

  pub(super) fn is_ready(&mut self, frame: &Frame) -> bool {
    if !self.compiles() {
      return false;
    }

    let id = frame.prototype;

    if self.tier.heat::<Native>(id, Value::LAYOUT) {
      let prototype = self.prototypes[id].clone();

      if self.tier.accepts(&prototype) {
        let heights = fy_compiler::heights(self, &prototype).unwrap();

        self.tier.compile(
          id,
          &prototype,
          &heights,
          self.constants.iter().as_slice(),
        );
      }
    }

    self.tier.is_entry(frame)
  }

  pub(super) fn native(
    &mut self,
    frame: &mut Frame,
    depth: usize,
  ) -> Result<bool> {
    let exit = self.tier.jit().run(&mut Native { vm: self }, *frame, depth);

    match exit {
      Exit::Finished => Ok(true),
      Exit::Step(next) => {
        *frame = next;

        self.dispatch::<true, false>(frame, depth)
      }
    }
  }

  fn try_allocate(&mut self, object: Object) -> Option<Value> {
    let size = Header::from(object).size();

    (!self.heap.is_full(size)).then(|| self.heap.allocate(object))
  }

  fn try_leaf(
    &mut self,
    instruction: Instruction,
    window: &[Value],
    left: Value,
    right: Value,
  ) -> Option<Value> {
    match instruction {
      Instruction::Access(name) => {
        if self.kind(left) == Kind::Host {
          None
        } else {
          self.access(left, name).ok()
        }
      }
      Instruction::Binary { operator, .. }
      | Instruction::JumpUnless { operator, .. } => {
        if self.heap.is_full(Header::Integer.size()) {
          match operator {
            Operator::Equal
            | Operator::Greater
            | Operator::GreaterOrEqual
            | Operator::Less
            | Operator::LessOrEqual => {}
            Operator::Add
            | Operator::Divide
            | Operator::Multiply
            | Operator::Quotient
            | Operator::Remainder
            | Operator::Subtract => return None,
          }
        }

        self.binary(operator, left, right).ok()
      }
      Instruction::Cell(_) => self.try_allocate(Object::Cell(left)),
      Instruction::Closure(id) => {
        let (closure, locals) = window.split_first().unwrap();

        let prototype = self.prototypes[id].clone();

        let captures = self.captures(&prototype, *closure, locals);

        self.try_allocate(Object::Closure {
          captures: &captures,
          prototype: id,
        })
      }
      Instruction::Instance(structure) => {
        let count = self.structures[structure].fields.len();

        self.try_allocate(Object::Instance {
          fields: &window[window.len() - count..],
          structure,
        })
      }
      Instruction::Intrinsic { intrinsic, .. } => {
        if self.heap.is_full(Header::Pair.size()) {
          return None;
        }

        self.intrinsic(intrinsic, left, right).ok()
      }
      Instruction::IsList => {
        Some(Value::boolean(self.kind(left) == Kind::List))
      }
      Instruction::IsMap => Some(Value::boolean(self.kind(left) == Kind::Map)),
      Instruction::List(count) => {
        if self.heap.is_full(count * Header::Pair.size()) {
          return None;
        }

        Some(self.list(&window[window.len() - count..]))
      }
      Instruction::StoreCapture(_) | Instruction::StoreCell(_) => {
        self.heap.set_cell(left.address(), right);

        Some(Value::NIL)
      }
      Instruction::Test(structure) => {
        Some(Value::boolean(self.is_instance(left, structure)))
      }
      _ => unreachable!("{instruction:?} is not a leaf"),
    }
  }
}

#[cfg(all(test, not(miri)))]
mod tests {
  use {
    super::*,
    pretty_assertions::assert_eq,
    std::panic::{self, AssertUnwindSafe},
  };

  #[test]
  fn arithmetic() {
    let values = [
      "-1",
      "-140737488355328",
      "0",
      "0.0",
      "-0.0",
      "1",
      "1.5",
      "140737488355327",
      "140737488355328",
      "3",
      "9223372036854775807",
      "\"foo\"",
      "(sqrt -1.0)",
      "[]",
      "[1]",
      "nil",
      "true",
    ];

    let run = |source: &str, threshold| {
      let mut vm = Vm::with_config(Config {
        threshold,
        ..Config::default()
      });

      vm.scope(|scope| {
        let value = scope.run("foo", source).unwrap();

        scope.display(value)
      })
    };

    for operator in Operator::ALL {
      let name = operator.name();

      let constants = values
        .iter()
        .map(|value| format!("(foo (fn (a) ({name} a {value})))"))
        .collect::<Vec<String>>()
        .join(" ");

      let source = format!(
        "(define values [{}])
         (define (foo f)
           (let loop (values values results [])
             (match values
               [] => results
               [first & rest] =>
                 (loop rest (cons (try (f first) (catch e => e)) results)))))
         (define (bar f) (foo (fn (a) (foo (fn (b) (f a b))))))
         [(bar (fn (a b) ({name} a b)))
          (bar (fn (a b) (if ({name} a b) 1 2)))
          {constants}]",
        values.join(" "),
      );

      assert_eq!(run(&source, Some(0)), run(&source, None));
    }
  }

  #[test]
  fn callbacks_compile() {
    let mut vm = Vm::new();

    vm.raw_function("foo", |scope, arguments| scope.call(arguments[0], &[]))
      .unwrap();

    vm.scope(|scope| {
      let value = scope
        .run("foo", "(define (bar) (foo (fn () 1))) (bar)")
        .unwrap();

      assert_eq!(scope.extract::<i64>(value).unwrap(), 1);
    });
  }

  #[test]
  fn large_functions_are_interpreted() {
    #[track_caller]
    fn case(count: usize, expected: bool) {
      let mut vm = Vm::new();

      let body = "(set! b (+ b (first [(bar a)]))) ".repeat(count);

      let source = format!(
        "(define (bar a) (+ a 1)) (define (foo a) (define b 0) {body} b) (foo 1)"
      );

      let value = vm.scope(|scope| {
        let value = scope.run("foo", &source).unwrap();

        scope.extract::<usize>(value).unwrap()
      });

      assert_eq!(value, 2 * count);

      let foo = vm
        .prototypes
        .position(|prototype| prototype.name == "foo")
        .unwrap();

      assert_eq!(vm.tier.jit().is_compiled(foo), expected);
    }

    case(1, true);
    case(50, true);
    case(500, false);
  }

  #[test]
  fn panics_unwind() {
    let mut vm = Vm::new();

    vm.define("foo", Value::object(0)).unwrap();

    let payload = panic::catch_unwind(AssertUnwindSafe(|| {
      vm.scope(|scope| scope.run("foo", "(length foo)").map(|_| ()))
    }))
    .unwrap_err();

    assert_eq!(payload.downcast_ref::<String>().unwrap(), "stale value");
  }
}
