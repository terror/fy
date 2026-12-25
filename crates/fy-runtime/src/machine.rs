use super::*;

mod arithmetic;
mod calls;
mod collections;
mod failures;
#[cfg(feature = "jit")]
mod native;
mod restarts;

type Arguments = (Vec<Value>, Vec<(NameId, Value)>);

impl Vm {
  const MAX_DEPTH: usize = 64;

  const MAX_FRAMES: usize = 1 << 18;
  const MAX_ROOTS: usize = 1 << 22;

  const POLL: u64 = 1 << 10;

  const WORK: usize = 1 << 10;

  fn advance(
    &mut self,
    frame: &mut Frame,
    depth: usize,
    traced: bool,
  ) -> Result {
    loop {
      #[cfg(feature = "jit")]
      if !traced && self.is_ready(frame) {
        if self.native(frame, depth)? {
          return Ok(());
        }

        continue;
      }

      let finished = if traced {
        self.dispatch_traced(frame, depth)?
      } else {
        self.dispatch::<false, false>(frame, depth)?
      };

      if finished {
        return Ok(());
      }
    }
  }

  fn assign(&mut self, to: Target, base: usize, value: Value) {
    match to {
      Target::Local(slot) => self.roots[base + slot.widen().index()] = value,
      Target::Stack => self.roots.push(value),
    }
  }

  fn burn(&mut self) -> Result {
    if self.metered { self.tick() } else { Ok(()) }
  }

  fn captured(&self, frame: &Frame, capture: CaptureId) -> Value {
    self.captured_by(self.roots[frame.base - 1], capture)
  }

  fn captured_by(&self, closure: Value, capture: CaptureId) -> Value {
    match self.heap.get(closure.address()) {
      Object::Closure { captures, .. } => captures[capture.index()],
      _ => unreachable!("functions that capture are closures"),
    }
  }

  fn captures(
    &self,
    prototype: &Prototype,
    closure: Value,
    locals: &[Value],
  ) -> Vec<Value> {
    prototype
      .captures
      .iter()
      .map(|capture| match capture {
        Capture::Capture(index) => self.captured_by(closure, *index),
        Capture::Slot(slot) => locals[slot.index()],
      })
      .collect()
  }

  fn cell(&self, cell: Value) -> Value {
    match self.heap.get(cell.address()) {
      Object::Cell(value) => value,
      _ => unreachable!("boxed variables are stored in cells"),
    }
  }

  fn closure(&mut self, frame: &Frame, id: PrototypeId) -> Result<Value> {
    let prototype = self.prototypes[id].clone();

    let count = prototype.captures.len();

    self.reserve(1 + count)?;

    let (closure, locals) = self.roots[frame.base - 1..].split_first().unwrap();

    let captures = self.captures(&prototype, *closure, locals);

    Ok(self.heap.allocate(Object::Closure {
      captures: &captures,
      prototype: id,
    }))
  }

  #[cfg(not(feature = "jit"))]
  #[expect(clippy::unused_self)]
  fn compiles(&self) -> bool {
    false
  }

  fn dispatch<const STEP: bool, const TRACED: bool>(
    &mut self,
    frame: &mut Frame,
    depth: usize,
  ) -> Result<bool> {
    let mut stepped = false;

    'frame: loop {
      if STEP {
        if stepped {
          return Ok(false);
        }
      } else if !TRACED && self.is_ready(frame) {
        return Ok(false);
      }

      let prototype = self.prototypes[frame.prototype].clone();

      let base = frame.base;

      let mut position = frame.position;

      loop {
        if STEP {
          if stepped {
            frame.position = position;
            return Ok(false);
          }

          stepped = true;
        }

        let instruction = prototype.code[position];

        position = position.next();

        frame.position = position;

        if TRACED {
          self.step(frame, &prototype, depth)?;
        }

        match instruction {
          Instruction::Access(name) => {
            let object = self.pop();
            let value = self.access(object, name)?;
            self.roots.push(value);
          }
          Instruction::AssignField(name) => self.assign_field(name)?,
          Instruction::AssignGlobal(index) => {
            self.global_value(index)?;
            self.globals[index] = self.pop();
          }
          Instruction::Binary {
            left,
            operator,
            right,
            to,
          } => {
            let right = self.operand(right, base);
            let left = self.operand(left, base);

            let value = match Self::fast(operator, left, right) {
              Some(value) => value,
              None => self.binary_slow(operator, left, right)?,
            };

            self.assign(to, base, value);
          }
          Instruction::Call(count) => {
            let start = self.roots.len() - count;

            if let Some(callee) = self.prepare(start, None, None)? {
              self.frames.push(mem::replace(frame, callee));
              continue 'frame;
            }
          }
          Instruction::CallWith(shape) => {
            let shape = &prototype.calls[shape];

            let start = self.roots.len() - shape.arguments.len();

            if let Some(callee) = self.prepare(start, Some(shape), None)? {
              self.frames.push(mem::replace(frame, callee));
              continue 'frame;
            }
          }
          Instruction::Capture(index) => {
            let value = self.captured(frame, index);
            self.roots.push(value);
          }
          Instruction::Cell(slot) => {
            self.reserve(Header::CELL_SIZE)?;

            let slot = base + slot.index();

            self.roots[slot] =
              self.heap.allocate(Object::Cell(self.roots[slot]));
          }
          Instruction::Closure(prototype) => {
            let closure = self.closure(frame, prototype)?;
            self.roots.push(closure);
          }
          Instruction::Constant(index) => {
            self.roots.push(self.constants[index]);
          }
          Instruction::Define(index) => self.globals[index] = self.pop(),
          Instruction::Defined(index) => {
            let defined = self.is_defined(index);
            self.roots.push(Value::boolean(defined));
          }
          Instruction::Duplicate => {
            self.roots.push(*self.roots.last().unwrap());
          }
          Instruction::EndHandler => {
            self.handlers.pop();
          }
          Instruction::Field(index) => {
            let instance = self.pop();

            let Object::Instance { fields, .. } =
              self.heap.get(instance.address())
            else {
              unreachable!("fields are only read from tested instances");
            };

            self.roots.push(fields[index.index()]);
          }
          Instruction::Find(target) => {
            let key = self.pop();
            let map = self.pop();

            match self.map_get(map, key)? {
              Some(value) => self.roots.push(value),
              None => position = target,
            }
          }
          Instruction::Global(index) => {
            let value = self.global_value(index)?;
            self.roots.push(value);
          }
          Instruction::Handler(target) => self.handlers.push(Handler {
            frames: self.frames.len(),
            height: self.roots.len(),
            target,
          }),
          Instruction::Instance(structure) => {
            let count = self.structures[structure].fields.len();

            self.reserve(1 + count)?;

            let start = self.roots.len() - count;

            let instance = self.heap.allocate(Object::Instance {
              fields: &self.roots[start..],
              structure,
            });

            self.roots.truncate(start);
            self.roots.push(instance);
          }
          Instruction::Interpolate(count) => {
            let start = self.roots.len() - count;

            let text = self.join(&self.roots[start..], "")?;

            self.roots.truncate(start);

            self.reserve(Header::String(text.len()).size())?;

            let value = self.heap.allocate(Object::String(&text));

            self.roots.push(value);
          }
          Instruction::Intrinsic {
            intrinsic,
            left,
            right,
            to,
          } => {
            if intrinsic == Intrinsic::Cons {
              self.reserve(Header::Pair.size())?;
            }

            let right = if intrinsic.arity() == 2 {
              self.operand(right, base)
            } else {
              Value::NIL
            };

            let left = self.operand(left, base);

            let value = self.intrinsic(intrinsic, left, right)?;

            self.assign(to, base, value);
          }
          Instruction::Invoke(shape) => {
            let shape = &prototype.calls[shape];

            if let Some(callee) = self.invoke(shape, None)? {
              self.frames.push(mem::replace(frame, callee));
              continue 'frame;
            }
          }
          Instruction::IsList => {
            let value = self.pop();
            let list = self.kind(value) == Kind::List;
            self.roots.push(Value::boolean(list));
          }
          Instruction::IsMap => {
            let value = self.pop();
            let map = self.kind(value) == Kind::Map;
            self.roots.push(Value::boolean(map));
          }
          Instruction::Iterate(target) => {
            let list = self.pop();

            match self.split(list) {
              Some((first, rest)) => self.roots.extend([rest, first]),
              None if list == Value::EMPTY_LIST => position = target,
              None => return Err(self.kind_error(Kind::List, list)),
            }
          }
          Instruction::Jump(target) => position = target,
          Instruction::JumpIfFalse { operand, target } => {
            if !self.operand(operand, base).is_truthy() {
              position = target;
            }
          }
          Instruction::JumpUnless {
            left,
            operator,
            right,
            target,
          } => {
            let right = self.operand(right, base);
            let left = self.operand(left, base);

            let value = match Self::fast(operator, left, right) {
              Some(value) => value,
              None => self.binary_slow(operator, left, right)?,
            };

            if value == Value::FALSE {
              position = target;
            }
          }
          Instruction::List(count) => {
            self.reserve(count * Header::Pair.size())?;

            let start = self.roots.len() - count;

            let items = self.roots.split_off(start);

            let list = self.list(&items);

            self.roots.push(list);
          }
          Instruction::ListWith(shape) => {
            let shape = &prototype.calls[shape];

            let start = self.roots.len() - shape.arguments.len();

            ensure! {
              !shape.arguments.iter().zip(&self.roots[start..]).any(
                |(argument, value)| {
                  matches!(argument, Argument::Spread)
                    && self.kind(*value) == Kind::Map
                }
              ),
              error::SpreadMap,
            }

            let count = self.count(start, Some(shape));

            self.reserve(count * Header::Pair.size())?;

            let (items, _) = self.gather(start, Some(shape))?;

            self.roots.truncate(start);

            let list = self.list(&items);

            self.roots.push(list);
          }
          Instruction::Load(slot) => {
            self.roots.push(self.roots[base + slot.index()]);
          }
          Instruction::Loop(target) => {
            self.burn()?;
            position = target;

            if !STEP && !TRACED && self.compiles() {
              frame.position = position;
              continue 'frame;
            }
          }
          Instruction::Map(entries) => {
            let entries = &prototype.entries[entries];

            let start = self.roots.len() - entries.len();

            self.reserve(Self::MAP_WORDS + self.entry_words(entries, start))?;

            let map = self.heap.allocate(Object::Map(&[]));

            let map = self.merge(map, entries, start)?;

            self.roots.truncate(start);
            self.roots.push(map);
          }
          Instruction::Move { from, to } => {
            let value = self.operand(from, base);
            self.roots[base + to.widen().index()] = value;
          }
          Instruction::NoMatch(slot) => {
            let value = self.roots[base + slot.index()];

            return Err(
              error::NoMatch {
                value: self.excerpt(value, true),
              }
              .build(),
            );
          }
          Instruction::Pop => {
            self.pop();
          }
          Instruction::Raise => {
            let value = self.pop();

            return Err(match self.caught.take() {
              Some((caught, error)) if caught.value.get() == value => error,
              _ => self.raised(value),
            });
          }
          Instruction::Return(operand) => {
            let value = self.operand(operand, base);

            self.roots.truncate(frame.base - 1);
            self.roots.push(value);

            if self.frames.len() == depth {
              return Ok(true);
            }

            *frame = self.frames.pop().unwrap();
            continue 'frame;
          }
          Instruction::Split {
            first,
            list,
            target,
          } => {
            let list = base + list.index();

            match self.split(self.roots[list]) {
              Some((item, rest)) => {
                self.roots[base + first.index()] = item;
                self.roots[list] = rest;
              }
              None => position = target,
            }
          }
          Instruction::Store(slot) => {
            self.roots[base + slot.index()] = self.pop();
          }
          Instruction::StoreCapture(index) => {
            let value = self.pop();
            let cell = self.captured(frame, index);
            self.heap.set_cell(cell.address(), value);
          }
          Instruction::StoreCell(slot) => {
            let value = self.pop();
            let cell = self.roots[base + slot.index()];
            self.heap.set_cell(cell.address(), value);
          }
          Instruction::Supplied(slot) => {
            let value = self.roots[base + slot.index()];
            self.roots.push(Value::boolean(value != Value::UNDEFINED));
          }
          Instruction::TailCall(count) => {
            let start = self.roots.len() - count;

            if let Some(callee) = self.prepare(start, None, Some(base))? {
              *frame = callee;
              continue 'frame;
            }
          }
          Instruction::TailCallWith(shape) => {
            let shape = &prototype.calls[shape];

            let start = self.roots.len() - shape.arguments.len();

            if let Some(callee) =
              self.prepare(start, Some(shape), Some(base))?
            {
              *frame = callee;
              continue 'frame;
            }
          }
          Instruction::TailInvoke(shape) => {
            let shape = &prototype.calls[shape];

            if let Some(callee) = self.invoke(shape, Some(base))? {
              *frame = callee;
              continue 'frame;
            }
          }
          Instruction::Test(structure) => {
            let value = self.pop();
            let matches = self.is_instance(value, structure);
            self.roots.push(Value::boolean(matches));
          }
          Instruction::Unbox(name) => {
            let cell = self.pop();

            let value = self.cell(cell);

            ensure! {
              value != Value::UNDEFINED,
              error::UsedEarly { name: self.name(name) },
            }

            self.roots.push(value);
          }
          Instruction::Undefine(slot) => {
            self.roots[base + slot.index()] = Value::UNDEFINED;
          }
          Instruction::With(entries) => {
            let value = self.with(&prototype.entries[entries])?;
            self.roots.push(value);
          }
          Instruction::Without(entries) => {
            let map = *self.roots.last().unwrap();

            self.map_kind(map)?;

            self.reserve(Self::MAP_WORDS)?;

            let map = self.pop();

            let map = prototype.entries[entries].iter().try_fold(
              map,
              |map, entry| match entry {
                MapEntry::Key(key) => {
                  self.map_remove(map, self.constants[*key])
                }
                MapEntry::Spread => Ok(map),
              },
            )?;

            self.roots.push(map);
          }
        }
      }
    }
  }

  #[cold]
  #[inline(never)]
  fn dispatch_traced(
    &mut self,
    frame: &mut Frame,
    depth: usize,
  ) -> Result<bool> {
    self.dispatch::<false, true>(frame, depth)
  }

  fn global_value(&self, index: GlobalId) -> Result<Value> {
    let value = self.globals[index];

    ensure! {
      value != Value::UNDEFINED,
      error::UsedEarly { name: self.name(self.global_names[index]) },
    }

    Ok(value)
  }

  #[cfg(not(feature = "jit"))]
  #[expect(clippy::unused_self)]
  fn is_ready(&self, _frame: &Frame) -> bool {
    false
  }

  fn operand(&mut self, operand: Operand, base: usize) -> Value {
    match operand {
      Operand::Constant(index) => self.constants[index.widen()],
      Operand::Local(slot) => self.roots[base + slot.widen().index()],
      Operand::Stack => self.pop(),
    }
  }

  fn pop(&mut self) -> Value {
    self.roots.pop().unwrap()
  }

  fn resume(&mut self, mut frame: Frame) -> Result {
    let traced = self.tracer.is_some() && !self.busy;

    let depth = self.frames.len();

    let handlers = self.handlers.len();

    loop {
      let result = self.advance(&mut frame, depth, traced);

      let Err(error) = result else {
        return Ok(());
      };

      let error = self.locate(error, &frame);

      if self.handlers.len() == handlers || error.is_fatal() {
        match self.pause(&error, &frame, depth) {
          Resumption::Abort => return Err(error),
          Resumption::Continue(next) => {
            frame = next;
            continue;
          }
          Resumption::Finish => return Ok(()),
        }
      }

      let Handler {
        frames,
        height,
        target,
      } = self.handlers.pop().unwrap();

      if let Some(handling) = self.frames.drain(frames..).next() {
        frame = handling;
      }

      self.roots.truncate(height);

      let value = self.error_value(&error);

      self.roots.push(value);

      self.caught = Some((self.root(value), error));

      frame.position = target;
    }
  }

  fn run(&mut self, frame: Frame) -> Result {
    ensure!(self.depth < Self::MAX_DEPTH, error::Recursion);

    ensure! {
      !self.tape.is_inside(),
      error::Unrecordable { what: "a host function that runs code" },
    }

    let state = (self.depth + 1, self.frames.len(), self.handlers.len());

    let guard = Guard::new(self, state, |vm, (depth, frames, handlers)| {
      mem::swap(&mut vm.depth, depth);
      vm.frames.truncate(*frames);
      vm.handlers.truncate(*handlers);
    });

    guard.target.resume(frame)
  }

  fn spend(&self, amount: u64) -> Result {
    let Some(fuel) = self.fuel.get() else {
      return Ok(());
    };

    self.fuel.set(Some(fuel.saturating_sub(amount)));

    ensure!(fuel >= amount, error::OutOfFuel);

    Ok(())
  }

  fn step(
    &mut self,
    frame: &Frame,
    prototype: &Prototype,
    depth: usize,
  ) -> Result {
    let Some(tracer) = &mut self.tracer else {
      return Ok(());
    };

    if prototype.script.origin == Origin::Prelude
      || !tracer.advance(
        self.frames.len(),
        frame.prototype,
        prototype,
        frame.position.previous(),
      )
    {
      return Ok(());
    }

    let calls = self.calls(frame, depth);

    self.monitored(|monitor, scope| monitor.stop(scope, &calls));

    Err(error::Interrupted.build())
  }

  #[cold]
  fn tick(&mut self) -> Result {
    self.spend(1)?;

    self.ticks = self.ticks.wrapping_add(1);

    if !self.ticks.is_multiple_of(Self::POLL) {
      return Ok(());
    }

    self.checkpoint()
  }

  pub(crate) fn unmetered<T>(&self, f: impl FnOnce() -> T) -> T {
    let (fuel, work) = (self.fuel.take(), self.work.get());

    let value = f();

    self.fuel.set(fuel);
    self.work.set(work);

    value
  }

  pub(crate) fn work(&self, steps: usize) -> Result {
    let work = self.work.get() + steps;

    self.work.set(work % Self::WORK);

    if work < Self::WORK {
      return Ok(());
    }

    self.check_interrupt()?;

    self.spend(u64::try_from(work / Self::WORK).unwrap())
  }
}

#[cfg(all(test, not(miri)))]
mod tests {
  use {super::*, pretty_assertions::assert_eq};

  #[track_caller]
  fn case(source: &str, expected: &str) {
    let mut vm = Vm::stress();

    let actual = vm.scope(|scope| {
      let value = scope
        .run("foo.fy", source)
        .unwrap_or_else(|error| panic!("{source}: {error}"));

      scope.display(value)
    });

    assert_eq!(actual, expected, "{source}");

    assert!(vm.frames.is_empty());
    assert!(vm.handlers.is_empty());
    assert_eq!(vm.roots, []);
  }

  #[track_caller]
  fn error(source: &str, expected: &str) {
    let mut vm = Vm::stress();

    let actual = vm.scope(|scope| {
      scope.run("foo", source).map(|value| scope.display(value))
    });

    assert_eq!(
      actual.map_err(|error| error.to_string()),
      Err(expected.replace('~', "`")),
      "{source}"
    );

    assert!(vm.frames.is_empty());
    assert!(vm.handlers.is_empty());
    assert_eq!(vm.roots, []);
  }

  #[test]
  fn field_spans() {
    #[track_caller]
    fn case(source: &str, expected: &str) {
      let error = Vm::new()
        .scope(|scope| scope.run("foo", source).map(|_| ()))
        .unwrap_err();

      assert_eq!(error.diagnostics()[0].span.text(source), expected);
    }

    case("{b: {}}.foo", ".");
    case("(define a {b: {}}) a.foo.bar.baz", "a.foo");
    case("(define a {b: {}}) a.b.foo.bar", "a.b.foo");
    case("(define a {b: {}}) (a.b.foo.bar)", "a.b.foo");
    case("(define a {b: {}}) (set! a.b.foo.bar 1)", "a.b.foo");
    case(
      "(macro (f a) a.b.foo.bar) (define a {b: {}}) (f a)",
      "(f a)",
    );
  }

  #[test]
  fn arithmetic() {
    case("(+ 1 2)", "3");
    case("(+)", "0");
    case("(+ 1 2 3.5)", "6.5");
    case("(- 5)", "-5");
    case("(- 10 1 2)", "7");
    case("(- 10 1 2 (* 1 3))", "4");
    case("(* 2 (+ 1 1 1) (- 9 1 1) 1)", "42");
    case("(+ -0.0 -0.0 -0.0)", "-0.0");
    case("(+ & [-0.0 -0.0 -0.0])", "-0.0");
    case("(let (x 1) (+ x (begin (set! x 5) x) x))", "11");
    case("(try (+ 1 nil (raise \"foo\")) (catch e => e))", "\"foo\"");
    case("(* 2 3 4)", "24");
    case("(/ 6 3)", "2.0");
    case("(/ 2)", "0.5");
    case("(+ 140737488355327 1)", "140737488355328");
    case("[(div 7 2) (mod 7 2) (div -7 2) (mod -7 2)]", "[3 1 -4 1]");
    case(
      "[(floor 1.5) (ceiling 1.5) (round 1.5) (abs -1)]",
      "[1 2 2 1]",
    );
    case("[(max 1 3 2) (min 2 1) (sqrt 4)]", "[3 1 2.0]");
    case(
      "[(< 1 2 3) (< 1 3 2) (>= 2 2) (< \"a\" \"b\")]",
      "[true false true true]",
    );
  }

  #[test]
  fn bindings() {
    case("(let (x 1 y (+ x 1)) [x y])", "[1 2]");
    case("(let (x 1 x (+ x 1)) x)", "2");
    case("(let ([a & b] [1 2 3]) [a b])", "[1 [2 3]]");
    case(
      "(let loop (i 0 sum 0) (if (= i 4) sum (loop (+ i 1) (+ sum i))))",
      "6",
    );
    case(
      "(define [q r] [3 1]) (define {a: b: [c]} {a: q b: [r]}) [a c]",
      "[3 1]",
    );
    case("(define x 1) (set! x 2) (update! x + 5) x", "7");
    case("(define-once x 1) (define y x) y", "1");
    case(
      "(define (f) (define x 1) (define (g) (set! x (+ x 1)) x) (g) (g)) (f)",
      "3",
    );
    case(
      "(define (f n)
         (define (even? n) (if (= n 0) true (odd? (- n 1))))
         (define (odd? n) (if (= n 0) false (even? (- n 1))))
         (even? n))
       (f 11)",
      "false",
    );
    case("(begin (define a 1)) (begin (define b 2) (+ a b))", "3");
    case(
      "(define fs (map [1 2] (fn (x) (fn () x)))) (map fs (fn (f) (f)))",
      "[1 2]",
    );
    case("(define (list + x) (+ x 2)) (list - 1)", "-1");
  }

  #[test]
  fn calls() {
    case("((fn (a & b) [a b]) 1 2 3)", "[1 [2 3]]");
    case("((fn ([a b] c: 4) [a b c]) [1 2] c: 3)", "[1 2 3]");
    case(
      "(define (f a b: c: (+ b 1) d: 9) [a b c d]) (f 1 b: 2 d: 3)",
      "[1 2 3 3]",
    );
    case(
      "(define (f a & r x: 0) [a r x]) (f & [1 2] 3 & {x: 5})",
      "[1 [2 3] 5]",
    );
    case("(define b 2) ((fn (b:) b) b:)", "2");
    case("(map [{a: 1} {a: 2}] .a)", "[1 2]");
    case(
      "(define m {f: (fn (x) (+ x 1))}) [(m.f 1) (.f m 2)]",
      "[2 3]",
    );
    case("(-> [3 1 2] sort (map (fn (x) (* x 2))) first)", "2");
    case("(define (f n) (if (= n 0) n (f (- n 1)))) (f 3000)", "0");
    case(
      "(define (f n) (if (= n 0) 0 (+ 1 (f (- n 1))))) (f 3000)",
      "3000",
    );
  }

  #[test]
  fn collections() {
    case("[1 & [2 3] & [] 4]", "[1 2 3 4]");
    case(
      "{& {a: 1 b: 2} b: 3 \"c d\": 4 5: 6}",
      "{a: 1 b: 3 \"c d\": 4 5: 6}",
    );
    case(
      "(define m {a: 1}) (define n (put m \"b\" 2)) [m n (remove n \"a\")]",
      "[{a: 1} {a: 1 b: 2} {b: 2}]",
    );
    case(
      "[(keys {a: 1}) (values {a: 1}) (entries {a: 1})]",
      "[[\"a\"] [1] [[\"a\" 1]]]",
    );
    case(
      "[(get {a: 1} \"a\") (get {a: 1} \"b\" 2) (get [1 2] 1)]",
      "[1 2 2]",
    );
    case(
      "[(contains? [1 2] 2) (contains? {a: 1} \"b\") (contains? \"foo\" \"oo\")]",
      "[true false true]",
    );
    case(
      "[(length \"fōo\") (length [1 2]) (length {}) (empty? [])]",
      "[3 2 0 true]",
    );
    case(
      "[(range 1 4) (take [1 2 3] 2) (drop [1 2 3] 2) (zip [1 2] [3 4 5])]",
      "[[1 2 3] [1 2] [3] [[1 3] [2 4]]]",
    );
    case(
      "(sort-by [[1 \"b\"] [0 \"a\"] [1 \"a\"]] first)",
      "[[0 \"a\"] [1 \"b\"] [1 \"a\"]]",
    );
    case(
      "[(find [1 2 3] (fn (x) (> x 1))) (any? [1] nil?) (all? [1] number?)]",
      "[2 false true]",
    );
    case("(append [1] [2 3] [4])", "[1 2 3 4]");
    case(
      "[(any? [nil 1] (fn (x) x)) (all? [1] (fn (x) x)) (all? [nil] (fn (x) x))]",
      "[true true false]",
    );
    error("(range 0 2.5)", "foo:1:1: expected integer, found float");
    error("(range 0.5 2)", "foo:1:1: expected integer, found float");
    error("(zip 1 [2])", "foo:1:1: no pattern matches 1");
    error("(zip [] 1)", "foo:1:1: no pattern matches 1");
  }

  #[test]
  fn control() {
    case(
      "[(and) (and 1 2) (and nil 2) (or) (or nil 2) (or 1 2)]",
      "[true 2 nil false 2 1]",
    );
    case("(cond false => 1 nil => 2 [] => 3 else => 4)", "3");
    case(
      "[(when true 1 2) (when false 1) (unless false 3) (unless true 3)]",
      "[2 nil 3 nil]",
    );
    case("(define n 0) (while (< n 3) (set! n (+ n 1))) n", "3");
    case(
      "(let loop (a 1 b 0) (if (= b 2) a (loop a (let (c (set! a 5)) (+ b 1)))))",
      "1",
    );
    case(
      "(define all []) (for (x [1 2] y [3 4]) (set! all (cons [x y] all))) all",
      "[[2 4] [2 3] [1 4] [1 3]]",
    );
    case(
      "(define fs []) (for (x [1 2]) (set! fs (cons (fn () x) fs))) (map fs (fn (f) (f)))",
      "[2 1]",
    );
  }

  #[test]
  fn equality() {
    case(
      "[(= 1 1.0) (= +nan +nan) (= \"a\" \"a\") (= 'a 'a) (= nil false)]",
      "[true false true true false]",
    );
    case("(= {a: 1 b: [2]} {b: [2] a: 1.0})", "true");
    case(
      "(struct A x) [(= (A 1) (A 1)) (= (A 1) (A 2)) (= A A)]",
      "[true false true]",
    );
  }

  #[test]
  fn errors() {
    error("(foo)", "foo:1:2: ~foo~ is not defined");
    error("(+ 1 \"a\")", "foo:1:1: expected number, found string");
    error("(* 9223372036854775807 2)", "foo:1:1: integer overflow");
    error("(/ 1 0)", "foo:1:1: division by zero");
    error("(* 1 2 nil)", "foo:1:1: expected number, found nil");
    error("(1 2)", "foo:1:1: expected function, found integer");
    error("((fn (a) a))", "foo:1:1: expected 1 argument, found 0");
    error(
      "((fn (a & b) a))",
      "foo:1:1: expected at least 1 argument, found 0",
    );
    error("(define (f a:) a) (f)", "foo:1:19: missing ~a:~");
    error(
      "(define (f a:) a) (f a: 1 a: 2)",
      "foo:1:19: ~a:~ is given more than once",
    );
    error("(define (f) 1) (f a: 2)", "foo:1:16: ~f~ takes no ~a:~");
    error(
      "(print a: 1)",
      "foo:1:1: built-in and host functions take no labels, found ~a:~",
    );
    error(
      "(define (f) x) (f) (define x 1)",
      "foo:1:13: ~x~ is used before its definition",
    );
    error(
      "x (define x 1)",
      "foo:1:1: ~x~ is used before its definition",
    );
    error(
      "(define (f) (define g (fn () x)) (g) (define x 1)) (f)",
      "foo:1:30: ~x~ is used before its definition",
    );
    error("(match 1 2 => 3)", "foo:1:1: no pattern matches 1");
    error("(map [1] (fn (x) (error \"bar {x}\")))", "foo:1:18: bar 1");
    error("(drop {} 0)", "foo:1:1: no pattern matches {}");
    error("(map 1 not)", "foo:1:1: no pattern matches 1");
    error("(take {} 0)", "foo:1:1: no pattern matches {}");
    error("(raise [1])", "foo:1:1: uncaught [1]");
    error("{a: 1}.b", "foo:1:7: expected a space before ~.~");
    error("(define m {a: 1}) m.b", "foo:1:19: missing key ~b~");
    error(
      "(struct A x) (define a (A 1)) a.y",
      "foo:1:31: ~A~ has no field or method ~y~",
    );
    error(
      "(struct A x) (with (A 1) y: 1)",
      "foo:1:14: ~A~ has no field or method ~y~",
    );
    error("(define x 1) x.y", "foo:1:14: integer has no field ~y~");
    error(
      "(define m {a: 1}) (set! m.a 2)",
      "foo:1:19: ~a~ can't be assigned because a map never changes, use ~with~ for a changed copy",
    );
    error("(define (f) (+ 1 (f))) (f)", "foo:1:18: too much recursion");
    error("[& {}]", "foo:1:1: maps can't be spread into lists");
    error(
      "(foo) (bar)",
      "foo:1:2: ~foo~ is not defined\nfoo:1:8: ~bar~ is not defined",
    );
  }

  #[test]
  fn exceptions() {
    case("(try 1 (catch _ => 2))", "1");
    case("(try (raise 1) (catch 2 => 3 1 => 4))", "4");
    case(
      "(try (error \"foo\") (catch (Error message) => message))",
      "\"foo\"",
    );
    case(
      "(try (/ 1 0) (catch e => e.message))",
      "\"division by zero\"",
    );
    case(
      "(try (try (raise 1) (catch 2 => 3)) (catch x => [x]))",
      "[1]",
    );
    case("(define x 0) [(try 1 (finally (set! x 2))) x]", "[1 2]");
    case(
      "(define x []) (try (try (raise 1) (finally (set! x (cons 2 x)))) (catch e => (set! x (cons e x)))) x",
      "[1 2]",
    );
    case(
      "(define (f n) (if (= n 0) (raise \"foo\") (+ 1 (f (- n 1))))) [1 (try (f 9) (catch e => e)) 2]",
      "[1 \"foo\" 2]",
    );
    case(
      "(struct NotFound) (try (map [1] (fn (_) (raise NotFound))) (catch NotFound => 1))",
      "1",
    );
    error("(try (error \"foo\") (catch 1 => 2))", "foo:1:6: foo");
    error("(try (error \"foo\") (finally 2))", "foo:1:6: foo");
    error(
      "(try 1 (catch _ => 2) (finally (error \"foo\")))",
      "foo:1:32: foo",
    );
  }

  #[test]
  fn excerpts() {
    let list = (0..100)
      .map(|i| i.to_string())
      .collect::<Vec<String>>()
      .join(" ");

    let list = &list[..199];

    error(
      "(match (range 0 100) 1 => 2)",
      &format!("foo:1:1: no pattern matches [{list}..."),
    );
    error(
      "(raise (range 0 100))",
      &format!("foo:1:1: uncaught [{list}..."),
    );
    error(
      "(get {} (range 0 100))",
      &format!("foo:1:1: missing key ~[{list}...~"),
    );
  }

  #[test]
  fn fuel_cannot_be_caught() {
    let mut vm = Vm::stress();

    vm.scope(|scope| scope.run("foo", "").map(|_| ()).unwrap());

    vm.fuel(Some(100));

    vm.scope(|scope| {
      assert_eq!(
        scope
          .run("foo", "(try (while true) (catch _ => 1))")
          .unwrap_err()
          .to_string(),
        "out of fuel"
      );
    });
  }

  #[test]
  fn fuel_limits_single_steps() {
    #[track_caller]
    fn case(source: &str) {
      let mut vm = Vm::new();

      vm.fuel(Some(100));

      let source = format!(
        "(define (repeat x n f) (if (= n 0) x (repeat (f x) (- n 1) f)))
         (define (double) (repeat [2 1] 20 (fn (x) [x x])))
         (define flat (repeat [2 1] 14 (fn (x) [& x & x])))
         {source}"
      );

      vm.scope(|scope| {
        assert_eq!(
          scope.run("foo", &source).unwrap_err().to_string(),
          "out of fuel",
        );
      });
    }

    case("(= (double) (double))");
    case("(= [(double)] [(double)])");
    case("(sort flat)");
    case("(string (double))");
  }

  #[test]
  fn host_recursion_is_limited() {
    let mut vm = Vm::new();

    vm.raw_function("foo", |scope, _| {
      let bar = scope.global("bar")?;

      scope.call(bar, &[])
    })
    .unwrap();

    vm.scope(|scope| {
      assert_eq!(
        scope
          .run("foo", "(define (bar) (foo))\n(bar)")
          .unwrap_err()
          .to_string(),
        "foo:1:15: too much recursion"
      );
    });
  }

  #[test]
  fn input() {
    let mut vm = Vm::stress();

    vm.input(io::Cursor::new("foo\r\n\nbar"));

    vm.scope(|scope| {
      let lines = scope
        .run("foo", "[(read-line) (read-line) (read-line) (read-line)]")
        .unwrap();

      assert_eq!(scope.display(lines), r#"["foo" "" "bar" nil]"#);
    });
  }

  #[test]
  fn functions_are_keys() {
    case(
      "(define fs (map (range 0 40) (fn (i) (fn () i))))
       (define m (fold fs {} (fn (m f) (put m f (f)))))
       (= (map fs (fn (f) (get m f))) (range 0 40))",
      "true",
    );
  }

  #[test]
  fn large_maps() {
    for key in ["i", "\"k{i}\"", "[i {a: i}]", "(append (range 0 32) [i])"] {
      let case = |body: &str, expected: &str| {
        case(
          &format!(
            "(define (key i) {key}) (define m (fold (range 0 40) {{}} (fn (m i) (put m (key i) i)))) {body}"
          ),
          expected,
        );
      };

      case("(= (values m) (range 0 40))", "true");
      case("(map [0 39 40] (fn (i) (get m (key i) nil)))", "[0 39 nil]");
      case("(take (values (put m (key 1) 9)) 3)", "[0 9 2]");
      case("(length (put (put m (key 1) 9) (key 40) 9))", "41");
      case("(length (remove (remove m (key 1)) (key 40)))", "39");
      case(
        "(values (fold (range 2 40) m (fn (m i) (remove m (key i)))))",
        "[0 1]",
      );
      case(
        "(= m (fold (range 0 40) m (fn (n i) (put (remove n (key i)) (key i) i))))",
        "true",
      );
      case("(= m (put m (key 1) 9))", "false");
    }

    case(
      "(define m (fold (range 0 40) {} (fn (m i) (put m i i)))) [(get m 1.0) (get m 1.5 nil) (length {& m & m a: 1})]",
      "[1 nil 41]",
    );
  }

  #[test]
  fn calls_are_traced() {
    #[track_caller]
    fn case(source: &str, expected: &[&str]) {
      let error = Vm::stress()
        .scope(|scope| scope.run("foo", source).map(|_| ()))
        .unwrap_err();

      assert_eq!(
        error.diagnostics()[0]
          .notes
          .iter()
          .map(Note::to_string)
          .collect::<Vec<String>>(),
        expected
          .iter()
          .map(|note| note.replace('~', "`"))
          .collect::<Vec<String>>()
      );
    }

    case("(+ 1 nil)", &[]);
    case(
      "(define (f x) (+ x nil)) (define (g) (f 1) 2) (g)",
      &[
        "in ~f~, reached from foo:1:38",
        "in ~g~, reached from foo:1:47",
      ],
    );
    case(
      "(map [1] (fn (x) (+ x nil)))",
      &["in a function, reached from foo:1:1"],
    );
    case(
      "(define (f x) (if (= x 0) nil (+ 1 (f (- x 1))))) (f 3)",
      &[
        "in ~f~, reached from foo:1:36",
        "in ~f~, reached from foo:1:51",
      ],
    );
    case(
      "(define (f x) (if (= x 0) nil (+ 1 (f (- x 1))))) (f 30)",
      &["in ~f~, reached from foo:1:36", "and from more calls"],
    );
  }

  #[test]
  fn keys_nest() {
    let source = "(define (f n) (let loop (n n m {}) (if (= n 0) m (loop (- n 1) (put {} m 1)))))";

    case(&format!("{source} (= (f 50) (f 50))"), "true");
    case(
      "(define (f n) (let loop (n (+ 200 n) l []) (if (= n 0) l (loop (- n 1) [l]))))
       (define m (fold (range 0 20) {} (fn (m i) (put m (f i) i))))
       (get m (f 5))",
      "5",
    );
    error(
      &format!("{source} (= (f 100) (f 100))"),
      "foo:1:81: too much recursion",
    );
  }

  #[test]
  fn macros() {
    case("(macro (f a) [a a]) (f 1)", "[1 1]");
    case("(macro (f) 1 2) (f)", "2");
    case("(define a (f 1)) (macro (f b) [b]) a", "[1]");
    case("(macro (f a) (+ a 1)) (define (g) (f 2)) (g)", "3");
    case(
      "(macro any (any) => false (any a) => a (any a b ...) => (let (c a) (if c c (any b ...)))) (define c 5) (any false nil c)",
      "5",
    );
    case(
      "(macro (swap a b) (let (c a) (set! a b) (set! b c))) (define c 1) (define d 2) (swap c d) [c d]",
      "[2 1]",
    );
    case("(define a 1) (macro (f) a) (let (a 2) (f))", "1");
    case("(macro (f) (+ 1 2)) (define (g +) (f)) (g 5)", "3");
    case(
      "(macro (f a) (if a 1 2)) (define (g if) (f true)) (g 5)",
      "1",
    );
    case(
      "(macro (f a b) (define (a) b)) (f g 1) (define (h) (f i 2) (i)) [(g) (h)]",
      "[1 2]",
    );
    case("(macro (f a) (define b a)) (define b 1) (f 2) b", "1");
    case("(macro (f a) (define b a) (define (c) b)) (f 2) 3", "3");
    case(
      "(macro (f (a b) ...) [[a ...] [b ...]]) (f (1 2) (3 4))",
      "[[1 3] [2 4]]",
    );
    case(
      "(macro (f [a b ...] ...) [[b ... a] ...]) (f [1 2 3] [4])",
      "[[2 3 1] [4]]",
    );
    case("(macro (f a ... b) [b a ...]) (f 1 2 3)", "[3 1 2]");
    case("(macro (f a b ...) [[a b] ...]) (f 1 2 3)", "[[1 2] [1 3]]");
    case(
      "(macro (f a b => c ...) (match a b => c ... _ => 0)) [(f 1 1 => 2) (f 3 1 => 2)]",
      "[2 0]",
    );
    case(
      "(macro (f a: b) {a: b}) [(f a: 1) (let (a 2) (f a:))]",
      "[{a: 1} {a: 2}]",
    );
    case("(macro (f a) (let (b a) {b:})) (f 1)", "{b: 1}");
    case("(macro (f a b) {(: a b)}) (f c 1)", "{c: 1}");
    case("(macro (f a b) {(: a b)}) (f \"\" 1)", "{\"\": 1}");
    case("(macro (f a b) (. a b)) (f {c: 1} c)", "1");
    case("(macro (f a) \"{a}!\") (f 1)", "\"1!\"");
    case("(macro (f a) 'a) (f (b c))", "[b c]");
    case("(macro (f a) `(b ,a)) (f 1)", "[b 1]");
    case("(macro (f a) (fn (b) (+ a b))) ((f 1) 2)", "3");
    case("(macro (f a b) (macro (a c) [b c])) (f g 1) (g 2)", "[1 2]");
    case(
      "(macro (f a b) (macro (a b ...) [b ...])) (f g c) (g 1 2)",
      "[1 2]",
    );
    case("(macro (f a) '(a ...)) (f 1)", "[1 ...]");
    case(
      "(macro (f a) (struct a b) (a 1)) (f Foo) (Foo? (Foo 1))",
      "true",
    );
    case("(macro (f a) (cond a => 1 else => 2)) (f false)", "2");
    case(
      "(macro (f a) (try a (catch b => [b]) (finally 1))) (f (raise 2))",
      "[2]",
    );
    case(
      "(macro (f a) (fn (b: 1) [a b])) (define b 2) [((f b)) ((f b) b: 3)]",
      "[[2 1] [2 3]]",
    );
    case("(macro (f) (fn (a:) a)) ((f) a: 1)", "1");
    case("(macro (f a) (fn ((: a 1)) a)) ((f b))", "1");
    case("(macro (f) (struct Foo a:)) (f) 1", "1");
    case(
      "(macro (f a) (macro (a {b: c}) {b: c})) (f g) (g {b: 1})",
      "{b: 1}",
    );
    case("(macro (f) 1) (define (g f) (f)) (g (fn () 2))", "2");
    case("(macro (f) 1) (define (g) (define (f) 2) (f)) (g)", "2");
    case("(define (f) (define (begin a) [a]) (begin 1)) (f)", "[1]");

    error(
      "(macro (f a) (+ a b)) (f 1)",
      "foo:1:23: ~b~ is not defined",
    );
  }

  #[test]
  fn macros_across_scripts() {
    let mut vm = Vm::stress();

    let mut case = |source: &str, expected: &str| {
      vm.scope(|scope| {
        let value = scope.run("foo", source).unwrap();
        assert_eq!(scope.display(value), expected);
      });
    };

    case("(define a 1) (macro (f) a)", "nil");
    case("(let (a 2) (f))", "1");
    case("(define (f) 3) (f)", "3");
  }

  #[test]
  fn macros_in_modules() {
    let mut vm = Vm::stress();

    vm.loader(|module| match module {
      "lib/foo" => Ok(
        "(define a 1) (define (g) a) (macro (h) (g)) (macro (f b) [(h) b]) (macro (bump) (set! a 2)) (struct Bar) (export Bar bump f)".into(),
      ),
      module => Err(error::UndefinedModule { module }.build()),
    });

    let mut case = |source: &str, expected: &str| {
      vm.scope(|scope| {
        let actual = match scope.run("foo", source) {
          Err(error) => error.to_string(),
          Ok(value) => scope.display(value),
        };

        assert_eq!(actual, expected.replace('~', "`"));
      });
    };

    case("(import lib/foo) (define a 5) (foo.f a)", "[1 5]");
    case("(import lib/foo only: [f]) (f 2)", "[1 2]");
    case("(import lib/foo) (define (g) 9) (foo.f 3)", "[1 3]");
    case("(import lib/foo) (foo.bump) (foo.f 1)", "[2 1]");
    case("(import lib/foo) (foo.Bar? foo.Bar)", "true");
    case(
      "(import lib/foo) (foo.h)",
      "foo:1:19: ~lib/foo~ does not export ~h~",
    );
  }

  #[test]
  fn memory_is_limited() {
    #[track_caller]
    fn case(source: &str) {
      let mut vm = Vm::new();

      vm.scope(|scope| scope.run("foo", "").map(|_| ()).unwrap());

      vm.memory(Some(1 << 20));

      vm.scope(|scope| {
        assert_eq!(
          scope.run("foo", source).unwrap_err().to_string(),
          "out of memory",
          "{source}"
        );
      });
    }

    for source in [
      "(define l []) (while true (set! l (cons 1 l)))",
      "(define l []) (while true (try (set! l (cons 1 l)) (catch _ => 1)))",
      "(define m {}) (define i 0) (while true (set! m (put m i i)) (set! i (+ i 1)))",
      "(define s \"a\") (while true (set! s \"{s}{s}\"))",
      "(define s \"a\") (while true (set! s (replace s \"a\" \"aa\")))",
      "(define l [1]) (while true (set! l [l l]) (string l))",
      "(define l [1]) (while true (set! l [& l & l]))",
      "(define (f & l) (+ 1 (f & l))) (f & (range 0 1000))",
      "(define i 0) (while true (symbol (string i)) (set! i (+ i 1)))",
      "(define s (join (range 0 10000) \"\")) (join (map (range 0 10000) (fn (_) s)) \"\")",
    ] {
      case(source);
    }

    let mut vm = Vm::new();

    vm.memory(Some(1 << 20));

    vm.scope(|scope| {
      scope
        .run("foo", "(define l []) (while true (set! l (cons 1 l)))")
        .unwrap_err();

      let value = scope
        .run("foo", "(set! l nil) (length (range 0 1000))")
        .unwrap();

      assert_eq!(scope.display(value), "1000");
    });
  }

  #[test]
  fn merges_stay_within_memory() {
    let mut vm = Vm::new();

    vm.memory(Some(1 << 20));

    vm.scope(|scope| {
      scope
        .run(
          "foo",
          "(define (f start) (fold (range start (+ start 2000)) {} (fn (m i) (put m i i))))
           (let (a (f 0) b (f 2000)) {& a & b})",
        )
        .unwrap();

      assert!(scope.vm.heap.size() <= scope.vm.memory);
    });
  }

  #[test]
  fn modules() {
    let mut vm = Vm::stress();

    vm.loader(|module| match module {
      "lib/foo" => Ok(
        "(struct Foo x) (define y 1) (define (f) (set! y (+ y 1)) y) (define z 2) (export Foo f y)".into(),
      ),
      "cycle" => Ok("(import cycle)".into()),
      "bad" => Ok("(+ 1 nil)".into()),
      module => Err(error::UndefinedModule { module }.build()),
    });

    let mut case = |source: &str, expected: &str| {
      vm.scope(|scope| {
        let actual = match scope.run("foo", source) {
          Err(error) => error.to_string(),
          Ok(value) => scope.display(value),
        };

        assert_eq!(actual, expected.replace('~', "`"));
      });
    };

    case(
      "(import lib/foo) (match (foo.Foo 3) (foo.Foo x) => [x (foo.f) foo.y])",
      "[3 2 2]",
    );
    case("(import lib/foo as: g only: [f]) (f)", "3");
    case("(import lib/foo as: g) (g.f)", "4");
    case(
      "(import lib/foo) foo.z",
      "foo:1:18: ~lib/foo~ does not export ~z~",
    );
    case(
      "(import lib/foo) foo",
      "foo:1:18: ~foo~ is a module and can't be used as a value",
    );
    case(
      "(import lib/foo only: [f]) (set! f 1)",
      "foo:1:34: ~f~ can't be assigned",
    );
    case("(import cycle)", "cycle.fy:1:9: ~cycle~ imports itself");
    case("(import bad)", "bad.fy:1:1: expected number, found nil");
    case("(import baz)", "foo:1:9: module ~baz~ was not found");
    case("(error)", "foo:1:1: expected at least 1 argument, found 0");
  }

  #[test]
  fn patterns() {
    #[track_caller]
    fn matches(value: &str, pattern: &str, expected: &str) {
      case(
        &format!(
          "(struct Foo a b: 2) (struct Bar) (match {value} {pattern} _ => 0)"
        ),
        expected,
      );
    }

    matches("1", "1 => 2", "2");
    matches("\"a\"", "\"a\" => 2", "2");
    matches("[1 2]", "[a] => a [a b] => b", "2");
    matches("[1 2]", "[a & b] => b", "[2]");
    matches("1", "[& a] => a", "0");
    matches("{a: 1 b: 2}", "{c:} => c {a: & r} => [a r]", "[1 {b: 2}]");
    matches("(Foo 1)", "(Foo x) => x", "1");
    matches("(Foo 1 b: 3)", "(Foo b: 2) => 1 (Foo b:) => b", "3");
    matches("(Foo b: 3 a: 4)", "(Foo x b: y) => [x y]", "[4 3]");
    matches("Bar", "(Foo _) => 1 Bar => 2", "2");
    matches("3", "(or 1 2) => 1 (when x (> x 2)) => x", "3");
    matches("[2 1]", "(or [1 x] [x 1]) => x", "2");
    matches("'(a 1)", "['b x] => 1 ['a x] => x", "1");
    matches(
      "[Foo? (Foo? (Foo 1)) (Foo? 1)]",
      "[_ a b] => [a b]",
      "[true false]",
    );
  }

  #[test]
  fn quotes() {
    case(
      "'(a \"b\" 1 [c] x: 2 p.q)",
      "[a \"b\" 1 [c] [: x 2] [. p q]]",
    );
    case(
      "(define x [2 3]) ~(1 ,(+ 1 1) ,@x a)"
        .replace('~', "`")
        .as_str(),
      "[1 2 2 3 a]",
    );
    for (source, expected) in [
      ("{a: ,x}", "{a: 1}"),
      ("(a & ,x)", "[a [& 1]]"),
      ("(a: ,x)", "[[: a 1]]"),
      ("(,x => [,x])", "[[=> 1 [1]]]"),
      ("(,x).a", "[. [1] a]"),
      ("(a ',x)", "[a [quote 1]]"),
      ("\"{(f ,x)}\"", "[interpolate [f 1]]"),
      ("(~(,x ,,x))", "[[quasiquote [[unquote x] [unquote 1]]]]"),
    ] {
      case(
        &format!("(define x 1) ~{source}").replace('~', "`"),
        expected,
      );
    }
    case(
      "[(quote a) .b print (fn () 1) sort]",
      "[a .b <print> <fn> <sort>]",
    );
  }

  #[test]
  fn redefinitions() {
    let mut vm = Vm::stress();

    vm.scope(|scope| {
      scope.run("foo", "(define (f) 1) (define (g) (f))").unwrap();
      scope
        .run("foo", "(define (f) 2) (define-once f 3)")
        .unwrap_err();
      scope.run("foo", "(define (f) 2)").unwrap();
      scope.run("foo", "(define-once f 3)").unwrap();

      let g = scope.global("g").unwrap();

      let value = scope.call(g, &[]).unwrap();

      assert_eq!(scope.display(value), "2");
    });
  }

  #[test]
  fn strings() {
    case("(let (x 1 y \"b\") \"a{x}{y}{[y]}\")", "\"a1b[\\\"b\\\"]\"");
    case("\"\\{\\n\"", "\"\\{\\n\"");
    case(
      "[(split \"a,b\" \",\") (join [1 \"a\"] \"-\") (trim \" a \") (words \" a b \")]",
      "[[\"a\" \"b\"] \"1-a\" \"a\" [\"a\" \"b\"]]",
    );
    case(
      "[(slice \"fōo\" 1 2) (characters \"ab\") (string 1 \"a\") (symbol \"a\")]",
      "[\"ō\" [\"a\" \"b\"] \"1a\" a]",
    );
    case(
      "[(replace \"aa\" \"a\" \"b\") (starts-with? \"ab\" \"a\") (ends-with? \"ab\" \"a\")]",
      "[\"bb\" true false]",
    );
    case(
      "[(uppercase \"a\") (lowercase \"A\") (parse-number \"-1\") (parse-number \"1.5\")]",
      "[\"A\" \"a\" -1 1.5]",
    );
    error("(parse-number \"a\")", "foo:1:1: ~a~ is not a number");
    error(
      "(parse-number \"9223372036854775808\")",
      "foo:1:1: integer is out of range",
    );
    error(
      "(slice \"ab\" -1 1)",
      "foo:1:1: slice from -1 to 1 is out of range for length 2",
    );
    error(
      "(slice \"ab\" 1 3)",
      "foo:1:1: slice from 1 to 3 is out of range for length 2",
    );
  }

  #[test]
  fn structs() {
    case(
      "(struct Foo a b c: (+ 1 2)) [(Foo 1 2) (Foo b: 1 a: 2 c: 4)]",
      "[(Foo 1 2 c: 3) (Foo 2 1 c: 4)]",
    );
    case(
      "(struct Foo a) (define x (Foo 1)) [(with x a: 2) x.a (map [3] Foo)]",
      "[(Foo 2) 1 [(Foo 3)]]",
    );
    case("(struct Foo) [Foo (Foo? Foo)]", "[Foo true]");
    error(
      "(struct Foo) (Foo)",
      "foo:1:14: ~Foo~ has no fields, write it without parentheses",
    );
    error("(struct Foo a) (Foo)", "foo:1:16: missing ~a:~");
  }
}
