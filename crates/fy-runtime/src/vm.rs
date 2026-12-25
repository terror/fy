use super::*;

#[cfg(all(test, not(miri)))]
mod definitions;
#[cfg(all(feature = "jit", test, not(miri)))]
mod jit;
#[cfg(all(test, not(miri)))]
mod machine;
#[cfg(all(test, not(miri)))]
mod recordings;
#[cfg(all(test, not(miri)))]
mod restarts;

type Arguments = (Vec<Value>, Vec<(NameId, Value)>);

pub struct Vm {
  pub(crate) aborted: bool,
  pub(crate) builtins: BTreeMap<String, Binding>,
  pub(crate) busy: bool,
  pub(crate) caught: Option<(Root, Error)>,
  pub(crate) classes: Table<ClassId, Rc<Class>>,
  pub(crate) depth: usize,
  pub(crate) frames: Vec<Frame>,
  pub(crate) global_names: Table<GlobalId, NameId>,
  pub(crate) handlers: Vec<Handler>,
  pub(crate) host: BTreeMap<String, GlobalId>,
  pub(crate) input: Box<dyn BufRead>,
  pub(crate) loans: Vec<Loan>,
  pub(crate) metered: bool,
  pub(crate) modules: Modules,
  pub(crate) monitor: Option<Rc<dyn Monitor>>,
  pub(crate) origins: Vec<Origin>,
  pub(crate) output: Box<dyn Write>,
  pub(crate) store: Store,
  pub(crate) tape: Tape,
  pub(crate) ticks: u64,
  #[cfg(feature = "jit")]
  pub(crate) tier: Tier,
  pub(crate) tracer: Option<Tracer>,
}

impl Default for Vm {
  fn default() -> Self {
    Self::new()
  }
}

impl Vm {
  pub(crate) const ERROR: StructureId = StructureId::FIRST;

  const MARGIN: usize = 1 << 12;

  const MAX_CALLS: usize = 8;

  const MAX_DEPTH: usize = 64;

  pub(crate) const MAX_FRAMES: usize = 1 << 18;

  pub(crate) const MAX_ROOTS: usize = 1 << 22;

  const MAX_SHOWN: usize = 64;

  const POLL: u64 = 1 << 10;

  pub(crate) fn access(
    &mut self,
    object: Value,
    name: NameId,
  ) -> Result<Value> {
    if self.store.kind(object) != Kind::Host {
      return self.store.access(object, name);
    }

    let name = self.store.name(name).to_string();

    self.scope(|scope| {
      let object = scope.push(object);

      let value = scope.get(object, &name)?;

      Ok(scope.resolve(value))
    })
  }

  pub(crate) fn adopt(&self, error: Error) -> Error {
    match &error {
      Error::Raised { value, .. } if self.store.unroot(value).is_err() => {
        error::Host {
          message: error.to_string(),
        }
        .build()
      }
      _ => error,
    }
  }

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

  pub(crate) fn apply(&mut self, start: usize) -> Result {
    if self.depth == 0 {
      self.store.meter.work.set(0);
    }

    let result = match self.prepare(start, None, None) {
      Ok(Some(frame)) => self.run(frame),
      Ok(None) => Ok(()),
      Err(error) => Err(error),
    };

    if result.is_err() {
      self.store.roots.truncate(start - 1);
    }

    result
  }

  fn assign(&mut self, to: Target, base: usize, value: Value) {
    match to {
      Target::Local(slot) => {
        self.store.roots[base + slot.widen().index()] = value;
      }
      Target::Stack => self.store.roots.push(value),
    }
  }

  fn assign_field(&mut self, name: NameId) -> Result {
    let object = self.store.pop();

    let value = self.store.pop();

    let name = self.store.name(name).to_string();

    if self.store.kind(object) != Kind::Host {
      return Err(
        error::Immutable {
          kind: self.store.kind(object),
          name,
        }
        .build(),
      );
    }

    self.scope(|scope| {
      let object = scope.push(object);

      let value = scope.push(value);

      scope.set(object, &name, value)
    })
  }

  pub fn attach(&mut self, monitor: impl Monitor + 'static) {
    self.store.inputs = Inputs::default();
    self.monitor = Some(Rc::new(monitor));
    self.meter();
  }

  fn bind(
    &mut self,
    prototype: &Prototype,
    start: usize,
    shape: Option<&CallShape>,
  ) -> Result {
    if prototype.rest {
      let count = self.count(start, shape);

      self.store.reserve(count * Header::Pair.size())?;
    }

    let (positional, labels) = self.gather(start, shape)?;

    let count = positional.len();

    let expected = prototype.positional;

    if count > expected && !prototype.rest {
      return Err(
        error::Arguments {
          actual: count,
          expected,
        }
        .build(),
      );
    }

    let mut slots = positional
      .iter()
      .copied()
      .take(expected)
      .chain(iter::repeat(Value::UNDEFINED))
      .take(expected)
      .collect::<Vec<Value>>();

    if prototype.rest {
      let rest = self
        .store
        .list(positional.get(expected..).unwrap_or_default());

      slots.push(rest);
    }

    let first = slots.len();

    slots.resize(first + prototype.labels.len(), Value::UNDEFINED);

    for (name, value) in labels {
      let slot = prototype
        .labels
        .iter()
        .position(|(label, _)| *label == name)
        .map(|index| first + index)
        .or_else(|| prototype.names.iter().position(|label| *label == name))
        .with_context(|| error::UnknownLabel {
          function: &prototype.name,
          name: self.store.name(name),
        })?;

      ensure! {
        slots[slot] == Value::UNDEFINED,
        error::DuplicateLabel { name: self.store.name(name) },
      }

      slots[slot] = value;
    }

    if let Some(index) = slots[..expected]
      .iter()
      .position(|value| *value == Value::UNDEFINED)
    {
      return Err(match prototype.names.get(index) {
        Some(name) if count == 0 => error::MissingLabel {
          name: self.store.name(*name),
        }
        .build(),
        _ if prototype.rest => error::ArgumentsMinimum {
          actual: count,
          expected,
        }
        .build(),
        _ => error::Arguments {
          actual: count,
          expected,
        }
        .build(),
      });
    }

    for ((name, required), value) in
      prototype.labels.iter().zip(&slots[first..])
    {
      ensure! {
        !required || *value != Value::UNDEFINED,
        error::MissingLabel { name: self.store.name(*name) },
      }
    }

    self.store.roots.truncate(start);
    self.store.roots.extend(slots);

    Ok(())
  }

  fn burn(&mut self) -> Result {
    if self.metered { self.tick() } else { Ok(()) }
  }

  pub(crate) fn call_entry(
    &self,
    function: Value,
    arguments: &[Value],
  ) -> Result<Option<Entry>> {
    match function.unpack() {
      Unpacked::Accessor(_) => return Ok(None),
      Unpacked::Function(_)
        if self
          .host
          .values()
          .any(|index| self.store.globals[*index] == function) =>
      {
        return Ok(None);
      }
      _ => {}
    }

    let (module, name) =
      self.exporter(function).context(error::Unrecordable {
        what: "a call to a function without a name",
      })?;

    Ok(Some(Entry::Call {
      arguments: arguments
        .iter()
        .map(|argument| Plain::new(self, *argument))
        .collect::<Result<Vec<Plain>>>()?,
      module,
      name,
    }))
  }

  fn callers(&self, frame: &Frame) -> impl Iterator<Item = Frame> {
    iter::once(*frame)
      .chain(self.frames.iter().rev().copied())
      .filter(|frame| {
        self.store.prototypes[frame.prototype].script.origin != Origin::Prelude
      })
  }

  fn calls(&self, frame: &Frame, depth: usize) -> Vec<Call> {
    let innermost = self.frames.len();

    iter::once((innermost, frame))
      .chain(self.frames.iter().enumerate().rev())
      .filter(|(_, frame)| {
        self.store.prototypes[frame.prototype].script.origin != Origin::Prelude
      })
      .take(Self::MAX_SHOWN)
      .map(|(index, frame)| {
        let prototype = &self.store.prototypes[frame.prototype];

        let script = &prototype.script;

        let function = self.store.roots[frame.base - 1];

        let position =
          prototype.spans[frame.position.previous()].position(&script.text);

        Call {
          frame: *frame,
          function: prototype.name.clone(),
          global: self.store.globals.position(|value| *value == function),
          index,
          name: script.name.clone(),
          position,
          restartable: index >= depth && !prototype.toplevel,
          text: script
            .text
            .lines()
            .nth(position.0 - 1)
            .unwrap_or_default()
            .into(),
          variables: self.variables(frame),
        }
      })
      .collect()
  }

  pub(crate) fn checkpoint(&mut self) -> Result {
    self.store.meter.check_interrupt()?;

    self.poll();

    Ok(())
  }

  pub(crate) fn class(&self, id: TypeId) -> Option<ClassId> {
    self.classes.position(|class| class.type_id == Some(id))
  }

  pub(crate) fn compile(
    &mut self,
    name: &str,
    source: &str,
    namespace: Namespace,
    origin: Origin,
    locals: &[String],
  ) -> Result<Program> {
    let module = fy_syntax::parse(name, source)
      .map_err(|diagnostics| error::Syntax { diagnostics }.build())?;

    let script = Rc::new(Script {
      name: name.into(),
      origin,
      text: source.into(),
    });

    self.compile_module(&script, &module, namespace, locals)
  }

  pub(crate) fn compile_module(
    &mut self,
    script: &Rc<Script>,
    module: &Module,
    namespace: Namespace,
    locals: &[String],
  ) -> Result<Program> {
    fy_compiler::compile(script, module, namespace, locals, self).map_err(
      |failure| match failure {
        Failure::Compile(errors) => error::Syntax {
          diagnostics: errors
            .into_iter()
            .map(|error| {
              Diagnostic::new(
                &script.name,
                &script.text,
                error.span,
                &error.kind,
              )
              .notes(error.notes())
            })
            .collect::<Vec<Diagnostic>>(),
        }
        .build(),
        Failure::Import(_, error)
          if error.is_fatal() || !error.diagnostics().is_empty() =>
        {
          error
        }
        Failure::Import(span, error) => error::Syntax {
          diagnostics: vec![Diagnostic::new(
            &script.name,
            &script.text,
            span,
            error,
          )],
        }
        .build(),
      },
    )
  }

  #[cfg(not(feature = "jit"))]
  #[expect(clippy::unused_self)]
  fn compiles(&self) -> bool {
    false
  }

  #[cfg(feature = "jit")]
  fn compiles(&self) -> bool {
    self.tier.is_enabled() && !self.metered
  }

  fn count(&self, start: usize, shape: Option<&CallShape>) -> usize {
    let values = &self.store.roots[start..];

    let Some(shape) = shape else {
      return values.len();
    };

    values
      .iter()
      .zip(&shape.arguments)
      .map(|(value, argument)| match argument {
        Argument::Spread => self.store.length(*value).unwrap_or_default(),
        Argument::Label(_) | Argument::Positional => 1,
      })
      .sum()
  }

  pub(crate) fn define(&mut self, name: &str, value: Value) -> Result {
    ensure! {
      !self.host.contains_key(name),
      error::DuplicateName { name },
    }

    let index = self.global(name);

    self.store.globals[index] = value;

    self.host.insert(name.into(), index);

    Ok(())
  }

  pub fn detach(&mut self) {
    self.store.inputs = Inputs::default();
    self.monitor = None;
    self.meter();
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

      let prototype = self.store.prototypes[frame.prototype].clone();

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
            let object = self.store.pop();
            let value = self.access(object, name)?;
            self.store.roots.push(value);
          }
          Instruction::AssignField(name) => self.assign_field(name)?,
          Instruction::AssignGlobal(index) => {
            self.global_value(index)?;
            self.store.globals[index] = self.store.pop();
          }
          Instruction::Binary {
            left,
            operator,
            right,
            to,
          } => {
            let right = self.operand(right, base);
            let left = self.operand(left, base);

            let value = match Store::fast(operator, left, right) {
              Some(value) => value,
              None => self.store.binary_slow(operator, left, right)?,
            };

            self.assign(to, base, value);
          }
          Instruction::Call(count) => {
            let start = self.store.roots.len() - count;

            if let Some(callee) = self.prepare(start, None, None)? {
              self.frames.push(mem::replace(frame, callee));
              continue 'frame;
            }
          }
          Instruction::CallWith(shape) => {
            let shape = &prototype.calls[shape];

            let start = self.store.roots.len() - shape.arguments.len();

            if let Some(callee) = self.prepare(start, Some(shape), None)? {
              self.frames.push(mem::replace(frame, callee));
              continue 'frame;
            }
          }
          Instruction::Capture(index) => {
            let value = self.store.captured(frame, index);
            self.store.roots.push(value);
          }
          Instruction::Cell(slot) => {
            self.store.reserve(Header::CELL_SIZE)?;

            let slot = base + slot.index();

            self.store.roots[slot] = self
              .store
              .heap
              .allocate(Object::Cell(self.store.roots[slot]));
          }
          Instruction::Closure(prototype) => {
            let closure = self.store.closure(frame, prototype)?;
            self.store.roots.push(closure);
          }
          Instruction::Constant(index) => {
            self.store.roots.push(self.store.constants[index]);
          }
          Instruction::Define(index) => {
            self.store.globals[index] = self.store.pop();
          }
          Instruction::Defined(index) => {
            let defined = self.is_defined(index);
            self.store.roots.push(Value::boolean(defined));
          }
          Instruction::Duplicate => {
            self.store.roots.push(*self.store.roots.last().unwrap());
          }
          Instruction::EndHandler => {
            self.handlers.pop();
          }
          Instruction::Field(index) => {
            let instance = self.store.pop();

            let Object::Instance { fields, .. } =
              self.store.heap.get(instance.address())
            else {
              unreachable!("fields are only read from tested instances");
            };

            self.store.roots.push(fields[index.index()]);
          }
          Instruction::Find(target) => {
            let key = self.store.pop();
            let map = self.store.pop();

            match self.store.map_get(map, key)? {
              Some(value) => self.store.roots.push(value),
              None => position = target,
            }
          }
          Instruction::Global(index) => {
            let value = self.global_value(index)?;
            self.store.roots.push(value);
          }
          Instruction::Handler(target) => self.handlers.push(Handler {
            frames: self.frames.len(),
            height: self.store.roots.len(),
            target,
          }),
          Instruction::Instance(structure) => {
            let count = self.store.structures[structure].fields.len();

            self.store.reserve(1 + count)?;

            let start = self.store.roots.len() - count;

            let instance = self.store.heap.allocate(Object::Instance {
              fields: &self.store.roots[start..],
              structure,
            });

            self.store.roots.truncate(start);
            self.store.roots.push(instance);
          }
          Instruction::Interpolate(count) => {
            let start = self.store.roots.len() - count;

            let text = self.store.join(&self.store.roots[start..], "")?;

            self.store.roots.truncate(start);

            self.store.reserve(Header::String(text.len()).size())?;

            let value = self.store.heap.allocate(Object::String(&text));

            self.store.roots.push(value);
          }
          Instruction::Intrinsic {
            intrinsic,
            left,
            right,
            to,
          } => {
            if intrinsic == Intrinsic::Cons {
              self.store.reserve(Header::Pair.size())?;
            }

            let right = if intrinsic.arity() == 2 {
              self.operand(right, base)
            } else {
              Value::NIL
            };

            let left = self.operand(left, base);

            let value = self.store.intrinsic(intrinsic, left, right)?;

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
            let value = self.store.pop();
            let list = self.store.kind(value) == Kind::List;
            self.store.roots.push(Value::boolean(list));
          }
          Instruction::IsMap => {
            let value = self.store.pop();
            let map = self.store.kind(value) == Kind::Map;
            self.store.roots.push(Value::boolean(map));
          }
          Instruction::Iterate(target) => {
            let list = self.store.pop();

            match self.store.split(list) {
              Some((first, rest)) => self.store.roots.extend([rest, first]),
              None if list == Value::EMPTY_LIST => position = target,
              None => return Err(self.store.kind_error(Kind::List, list)),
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

            let value = match Store::fast(operator, left, right) {
              Some(value) => value,
              None => self.store.binary_slow(operator, left, right)?,
            };

            if value == Value::FALSE {
              position = target;
            }
          }
          Instruction::List(count) => {
            self.store.reserve(count * Header::Pair.size())?;

            let start = self.store.roots.len() - count;

            let items = self.store.roots.split_off(start);

            let list = self.store.list(&items);

            self.store.roots.push(list);
          }
          Instruction::ListWith(shape) => {
            let shape = &prototype.calls[shape];

            let start = self.store.roots.len() - shape.arguments.len();

            ensure! {
              !shape.arguments.iter().zip(&self.store.roots[start..]).any(
                |(argument, value)| {
                  matches!(argument, Argument::Spread)
                    && self.store.kind(*value) == Kind::Map
                }
              ),
              error::SpreadMap,
            }

            let count = self.count(start, Some(shape));

            self.store.reserve(count * Header::Pair.size())?;

            let (items, _) = self.gather(start, Some(shape))?;

            self.store.roots.truncate(start);

            let list = self.store.list(&items);

            self.store.roots.push(list);
          }
          Instruction::Load(slot) => {
            self.store.roots.push(self.store.roots[base + slot.index()]);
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

            let start = self.store.roots.len() - entries.len();

            self.store.reserve(
              Store::MAP_WORDS + self.store.entry_words(entries, start),
            )?;

            let map = self.store.heap.allocate(Object::Map(&[]));

            let map = self.store.merge(map, entries, start)?;

            self.store.roots.truncate(start);
            self.store.roots.push(map);
          }
          Instruction::Move { from, to } => {
            let value = self.operand(from, base);
            self.store.roots[base + to.widen().index()] = value;
          }
          Instruction::NoMatch(slot) => {
            let value = self.store.roots[base + slot.index()];

            return Err(
              error::NoMatch {
                value: self.store.excerpt(value, true),
              }
              .build(),
            );
          }
          Instruction::Pop => {
            self.store.pop();
          }
          Instruction::Raise => {
            let value = self.store.pop();

            return Err(match self.caught.take() {
              Some((caught, error)) if caught.value.get() == value => error,
              _ => self.raised(value),
            });
          }
          Instruction::Return(operand) => {
            let value = self.operand(operand, base);

            self.store.roots.truncate(frame.base - 1);
            self.store.roots.push(value);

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

            match self.store.split(self.store.roots[list]) {
              Some((item, rest)) => {
                self.store.roots[base + first.index()] = item;
                self.store.roots[list] = rest;
              }
              None => position = target,
            }
          }
          Instruction::Store(slot) => {
            self.store.roots[base + slot.index()] = self.store.pop();
          }
          Instruction::StoreCapture(index) => {
            let value = self.store.pop();
            let cell = self.store.captured(frame, index);
            self.store.heap.set_cell(cell.address(), value);
          }
          Instruction::StoreCell(slot) => {
            let value = self.store.pop();
            let cell = self.store.roots[base + slot.index()];
            self.store.heap.set_cell(cell.address(), value);
          }
          Instruction::Supplied(slot) => {
            let value = self.store.roots[base + slot.index()];
            self
              .store
              .roots
              .push(Value::boolean(value != Value::UNDEFINED));
          }
          Instruction::TailCall(count) => {
            let start = self.store.roots.len() - count;

            if let Some(callee) = self.prepare(start, None, Some(base))? {
              *frame = callee;
              continue 'frame;
            }
          }
          Instruction::TailCallWith(shape) => {
            let shape = &prototype.calls[shape];

            let start = self.store.roots.len() - shape.arguments.len();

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
            let value = self.store.pop();
            let matches = self.store.is_instance(value, structure);
            self.store.roots.push(Value::boolean(matches));
          }
          Instruction::Unbox(name) => {
            let cell = self.store.pop();

            let value = self.store.cell(cell);

            ensure! {
              value != Value::UNDEFINED,
              error::UsedEarly { name: self.store.name(name) },
            }

            self.store.roots.push(value);
          }
          Instruction::Undefine(slot) => {
            self.store.roots[base + slot.index()] = Value::UNDEFINED;
          }
          Instruction::With(entries) => {
            let value = self.store.with(&prototype.entries[entries])?;
            self.store.roots.push(value);
          }
          Instruction::Without(entries) => {
            let map = *self.store.roots.last().unwrap();

            self.store.map_kind(map)?;

            self.store.reserve(Store::MAP_WORDS)?;

            let map = self.store.pop();

            let map = prototype.entries[entries].iter().try_fold(
              map,
              |map, entry| match entry {
                MapEntry::Key(key) => {
                  self.store.map_remove(map, self.store.constants[*key])
                }
                MapEntry::Spread => Ok(map),
              },
            )?;

            self.store.roots.push(map);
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

  fn enter(
    &mut self,
    index: PrototypeId,
    start: usize,
    shape: Option<&CallShape>,
    base: Option<usize>,
  ) -> Result<Option<Frame>> {
    self.burn()?;

    ensure! {
      self.frames.len() < Self::MAX_FRAMES
        && self.store.roots.len() < Self::MAX_ROOTS,
      error::Recursion,
    }

    let prototype = &self.store.prototypes[index];

    let locals = prototype.locals;

    let count = self.store.roots.len() - start;

    if shape.is_some_and(|shape| !shape.is_simple())
      || prototype.rest
      || !prototype.labels.is_empty()
      || count != prototype.positional
    {
      let prototype = prototype.clone();

      self.bind(&prototype, start, shape)?;
    }

    let base = if let Some(base) = base {
      let end = self.store.roots.len();

      self.store.roots.copy_within(start - 1..end, base - 1);
      self.store.roots.truncate(base + end - start);

      base
    } else {
      start
    };

    if self.monitor.is_some() {
      self.store.inputs.save(base, &self.store.roots[base..]);
    }

    self.store.roots.resize(base + locals, Value::NIL);

    Ok(Some(Frame {
      base,
      position: Address::FIRST,
      prototype: index,
    }))
  }

  fn error_value(&mut self, error: &Error) -> Value {
    if let Error::Raised { value, .. } = error
      && let Ok(value) = self.store.unroot(value)
    {
      return value;
    }

    let message = error.to_string();

    let message_header = Header::String(message.len());

    let instance = Header::Instance {
      fields: 1,
      structure: Self::ERROR,
    };

    self.store.collect(message_header.size() + instance.size());

    let message = self.store.heap.allocate(Object::String(&message));

    self.store.heap.allocate(Object::Instance {
      fields: &[message],
      structure: Self::ERROR,
    })
  }

  pub(crate) fn execute(
    &mut self,
    prototype: PrototypeId,
    places: &[Place],
  ) -> Result {
    self.store.collect(1);

    let closure = self.store.heap.allocate(Object::Closure {
      captures: &[],
      prototype,
    });

    self.store.roots.push(closure);

    let start = self.store.roots.len();

    for place in places {
      self.store.roots.push(self.read(*place));
    }

    self.apply(start)
  }

  pub(crate) fn exported(
    &self,
    module: Option<&str>,
    name: &str,
  ) -> Option<Value> {
    let bindings = match module {
      None => &self.modules.main.bindings,
      Some(module) => &self.namespace(module)?.bindings,
    };

    match bindings
      .get(&name.into())
      .or_else(|| self.builtins.get(name))?
    {
      Binding::Global { index, .. } => Some(self.store.globals[*index]),
      Binding::Host | Binding::Macro(_) | Binding::Module(_) => None,
      Binding::Structure(index) => Some(Value::structure(*index)),
    }
  }

  fn exporter(&self, function: Value) -> Option<(Option<String>, String)> {
    let modules =
      self
        .modules
        .states
        .iter()
        .filter_map(|(module, state)| match state {
          ModuleState::Loaded(namespace) => {
            Some((Some(module.clone()), namespace))
          }
          ModuleState::Loading => None,
        });

    iter::once((None, &self.modules.main))
      .chain(modules)
      .flat_map(|(module, namespace)| {
        namespace
          .bindings
          .keys()
          .map(move |name| (module.clone(), name.text.clone()))
      })
      .chain(self.builtins.keys().map(|name| (None, name.clone())))
      .find(|(module, name)| {
        self.exported(module.as_deref(), name) == Some(function)
      })
  }

  fn finish(&mut self, call: &Call, value: Value, depth: usize) -> Resumption {
    self.store.roots.truncate(call.frame.base - 1);
    self.store.roots.push(value);
    self.frames.truncate(call.index);

    if self.frames.len() == depth {
      Resumption::Finish
    } else {
      Resumption::Continue(self.frames.pop().unwrap())
    }
  }

  pub fn fuel(&mut self, fuel: Option<u64>) {
    self.store.meter.fuel.set(fuel);
    self.meter();
  }

  pub fn function<Signature>(
    &mut self,
    name: &str,
    function: impl Function<Signature>,
  ) -> Result {
    self.raw_function(name, move |scope, arguments| {
      function.call(scope, arguments)
    })
  }

  fn gather(
    &mut self,
    start: usize,
    shape: Option<&CallShape>,
  ) -> Result<Arguments> {
    let values = self.store.roots[start..].to_vec();

    let Some(shape) = shape else {
      return Ok((values, Vec::new()));
    };

    let mut positional = Vec::new();

    let mut labels = Vec::<(NameId, Value)>::new();

    for (value, argument) in values.into_iter().zip(&shape.arguments) {
      match argument {
        Argument::Label(name) => labels.push((*name, value)),
        Argument::Positional => positional.push(value),
        Argument::Spread => match self.store.kind(value) {
          Kind::List => positional.extend(self.store.items(value)?),
          Kind::Map => {
            for entry in self.store.map_entries(value)?.into_owned().chunks(2) {
              let name = self
                .store
                .string_value(entry[0])
                .map(str::to_string)
                .with_context(|| error::UnexpectedKind {
                  actual: self.store.kind(entry[0]),
                  expected: Kind::String,
                })?;

              labels.push((self.store.intern(&name), entry[1]));
            }
          }
          kind => return Err(error::Spread { kind }.build()),
        },
      }
    }

    Ok((positional, labels))
  }

  fn global_value(&self, index: GlobalId) -> Result<Value> {
    let value = self.store.globals[index];

    ensure! {
      value != Value::UNDEFINED,
      error::UsedEarly { name: self.store.name(self.global_names[index]) },
    }

    Ok(value)
  }

  pub fn input(&mut self, input: impl BufRead + 'static) {
    self.input = Box::new(input);
  }

  pub(crate) fn install(
    &mut self,
    origin: &Origin,
    program: &Program,
  ) -> Result {
    let previous =
      mem::replace(self.modules.namespace(origin)?, program.namespace.clone());

    let changed = previous
      .bindings
      .iter()
      .filter(|(name, binding)| {
        program.namespace.bindings.get(name) != Some(binding)
      })
      .filter_map(|(_, binding)| match binding {
        Binding::Macro(transformer) => Some(transformer.clone()),
        Binding::Global { .. }
        | Binding::Host
        | Binding::Module(_)
        | Binding::Structure(_) => None,
      })
      .collect::<Vec<Rc<Transformer>>>();

    let programs = match self.reexpand(&changed, &program.defined) {
      Err(error) => {
        *self.modules.namespace(origin)? = previous;
        return Err(error);
      }
      Ok(programs) => programs,
    };

    for program in programs {
      let script = self.store.prototypes[program.prototype].script.clone();

      self.modules.remember(&script, &program);
      self.execute(program.prototype, &[])?;
      self.store.roots.pop();
    }

    let script = self.store.prototypes[program.prototype].script.clone();

    self.modules.remember(&script, program);

    Ok(())
  }

  fn invoke(
    &mut self,
    shape: &CallShape,
    base: Option<usize>,
  ) -> Result<Option<Frame>> {
    let start = self.store.roots.len() - shape.arguments.len();

    let name = shape.name.unwrap();

    let receiver = self.store.roots[start - 1];

    if self.store.kind(receiver) == Kind::Host {
      self.positional(start, Some(shape))?;
      self.invoke_host(start, name, false)?;
      return Ok(None);
    }

    self.store.roots[start - 1] = self.access(receiver, name)?;

    self.prepare(start, Some(shape), base)
  }

  fn invoke_host(
    &mut self,
    start: usize,
    name: NameId,
    accessor: bool,
  ) -> Result {
    let name = self.store.name(name).to_string();

    let value = self.scope(|scope| {
      let handles = scope.handles(start - 1);

      let (object, arguments) = handles.split_first().unwrap();

      let value = if accessor
        && arguments.is_empty()
        && !scope.is_method(*object, &name)?
      {
        scope.get(*object, &name)?
      } else {
        scope.invoke(*object, &name, arguments)?
      };

      Ok(scope.resolve(value))
    })?;

    self.store.roots.truncate(start - 1);
    self.store.roots.push(value);

    Ok(())
  }

  fn is_current(
    &mut self,
    script: &Rc<Script>,
    definition: &Definition,
  ) -> bool {
    let index = definition.index;

    let is_bound =
      self
        .modules
        .namespace(&script.origin)
        .is_ok_and(|namespace| {
          matches!(
            namespace.bindings.get(&definition.name),
            Some(Binding::Global { index: bound, .. }) if *bound == index
          )
        });

    is_bound
      && matches!(
        self.store.globals[index].unpack(),
        Unpacked::Object(address) if matches!(
          self.store.heap.get(address),
          Object::Closure { prototype, .. }
            if Rc::ptr_eq(&self.store.prototypes[prototype].script, script)
        )
      )
  }

  #[cfg(not(feature = "jit"))]
  #[expect(clippy::unused_self)]
  fn is_ready(&self, _frame: &Frame) -> bool {
    false
  }

  #[cfg(feature = "jit")]
  fn is_ready(&mut self, frame: &Frame) -> bool {
    if !self.compiles() {
      return false;
    }

    let id = frame.prototype;

    if self.tier.heat::<Bridge>(id, Value::LAYOUT) {
      let prototype = self.store.prototypes[id].clone();

      if self.tier.accepts(&prototype) {
        let heights = fy_compiler::heights(self, &prototype).unwrap();

        self.tier.compile(
          id,
          &prototype,
          &heights,
          self.store.constants.iter().as_slice(),
        );
      }
    }

    self.tier.is_entry(frame)
  }

  pub(crate) fn load(&mut self, module: &str) -> Result<String> {
    let undefined = || error::UndefinedModule { module }.build();

    match self.tape.play().transpose()? {
      None => {}
      Some(Entry::Module { name, source }) if name == module => {
        return source.ok_or_else(undefined);
      }
      Some(_) => return Err(error::Diverged.build()),
    }

    let result = self.modules.loader.clone().ok_or_else(undefined)?(module);

    self.tape.record(|| Entry::Module {
      name: module.into(),
      source: result.as_ref().ok().cloned(),
    })?;

    result
  }

  pub(crate) fn load_prelude(&mut self) {
    if !self.store.structures.is_empty() {
      return;
    }

    let state = (Cell::new(None), BTreeMap::new(), usize::MAX, false);

    let guard = Guard::new(self, state, |vm, (fuel, host, memory, metered)| {
      mem::swap(&mut vm.store.meter.fuel, fuel);
      mem::swap(&mut vm.host, host);
      mem::swap(&mut vm.store.memory, memory);
      mem::swap(&mut vm.metered, metered);
    });

    let vm = &mut *guard.target;

    let Program {
      namespace,
      prototype,
      ..
    } = vm
      .compile(
        "prelude.fy",
        include_str!("prelude.fy"),
        Namespace::default(),
        Origin::Prelude,
        &[],
      )
      .unwrap();

    vm.execute(prototype, &[]).unwrap();

    vm.store.roots.pop();

    vm.builtins.extend(namespace.bindings.into_iter().map(
      |(name, binding)| {
        let binding = match binding {
          Binding::Global { index, .. } => Binding::Global {
            assignable: false,
            index,
          },
          binding => binding,
        };

        (name.text, binding)
      },
    ));

    vm.builtins.remove("sort-items");
  }

  pub fn loader(&mut self, loader: impl Fn(&str) -> Result<String> + 'static) {
    self.modules.loader = Some(Rc::new(loader));
  }

  fn locate(&mut self, error: Error, frame: &Frame) -> Error {
    let error = self.adopt(error);

    if error.is_fatal()
      || matches!(
        error,
        Error::Raised {
          diagnostic: Some(_),
          ..
        } | Error::Syntax { .. }
      )
    {
      return error;
    }

    self.aborted = false;

    let value = self.error_value(&error);

    let message = match error {
      Error::Raised { message, .. } => message,
      error => error.to_string(),
    };

    let origin = self.callers(frame).next().unwrap_or(*frame);

    let prototype = &self.store.prototypes[origin.prototype];

    let diagnostic = Diagnostic::new(
      &prototype.script.name,
      &prototype.script.text,
      prototype.spans[origin.position.previous()],
      &message,
    )
    .notes(self.trace(frame));

    let value = self.store.root(value);

    Error::Raised {
      diagnostic: Some(diagnostic.into()),
      message,
      value,
    }
  }

  pub fn memory(&mut self, bytes: Option<usize>) {
    self.store.memory =
      bytes.map_or(usize::MAX, |bytes| bytes / size_of::<u64>());
    self.store.heap.limit(self.store.memory);
  }

  pub(crate) fn meter(&mut self) {
    self.metered = self.store.meter.fuel.get().is_some()
      || self.store.meter.interrupt.is_some()
      || self.monitor.is_some();
  }

  pub(crate) fn monitored<T>(
    &mut self,
    f: impl FnOnce(&dyn Monitor, &mut Scope) -> T,
  ) -> Option<T> {
    let monitor = self.monitor.clone()?;

    let suspension = Suspension {
      busy: true,
      ..Suspension::default()
    };

    let guard = Guard::new(self, suspension, Suspension::swap);

    Some(guard.target.scope(|scope| f(monitor.as_ref(), scope)))
  }

  #[cfg(feature = "jit")]
  fn native(&mut self, frame: &mut Frame, depth: usize) -> Result<bool> {
    let exit = self.tier.jit().run(&mut Bridge { vm: self }, *frame, depth);

    match exit {
      Exit::Finished => Ok(true),
      Exit::Step(next) => {
        *frame = next;

        self.dispatch::<true, false>(frame, depth)
      }
    }
  }

  pub fn new() -> Self {
    Self::with_config(Config::default())
  }

  fn operand(&mut self, operand: Operand, base: usize) -> Value {
    match operand {
      Operand::Constant(index) => self.store.constants[index.widen()],
      Operand::Local(slot) => self.store.roots[base + slot.widen().index()],
      Operand::Stack => self.store.pop(),
    }
  }

  pub fn output(&mut self, output: impl Write + 'static) {
    self.output = Box::new(output);
  }

  fn pause(
    &mut self,
    error: &Error,
    frame: &Frame,
    depth: usize,
  ) -> Resumption {
    if self.aborted
      || self.monitor.is_none()
      || !self.handlers.is_empty()
      || error.is_fatal()
      || matches!(error, Error::Syntax { .. })
      || self.frames.len() + Self::MARGIN > Self::MAX_FRAMES
      || self.store.roots.len() + Self::MARGIN > Self::MAX_ROOTS
    {
      return Resumption::Abort;
    }

    let calls = self.calls(frame, depth);

    if !calls.iter().any(|call| call.restartable) {
      return Resumption::Abort;
    }

    let mut failure = None::<Error>;

    loop {
      let restart = self
        .monitored(|monitor, scope| {
          monitor.pause(scope, failure.as_ref().unwrap_or(error), &calls)
        })
        .unwrap_or(Restart::Abort);

      let result = match restart {
        Restart::Abort => {
          self.aborted = true;
          return Resumption::Abort;
        }
        Restart::Retry(index) => Self::restartable(&calls, index)
          .and_then(|call| self.retry(call, depth)),
        Restart::Return(index, root) => Self::restartable(&calls, index)
          .and_then(|call| {
            let value = self.store.unroot(&root)?;

            Ok(self.finish(call, value, depth))
          }),
      };

      match result {
        Ok(resumption) => return resumption,
        Err(error) => failure = Some(error),
      }
    }
  }

  pub fn poll(&mut self) {
    if !self.busy {
      self.monitored(|monitor, scope| monitor.poll(scope));
    }
  }

  fn positional(&mut self, start: usize, shape: Option<&CallShape>) -> Result {
    if shape.is_none_or(CallShape::is_simple) {
      return Ok(());
    }

    let (positional, labels) = self.gather(start, shape)?;

    if let Some((name, _)) = labels.first() {
      return Err(
        error::UnexpectedLabel {
          name: self.store.name(*name),
        }
        .build(),
      );
    }

    self.store.roots.truncate(start);
    self.store.roots.extend(positional);

    Ok(())
  }

  #[expect(clippy::inline_always)]
  #[inline(always)]
  fn prepare(
    &mut self,
    start: usize,
    shape: Option<&CallShape>,
    base: Option<usize>,
  ) -> Result<Option<Frame>> {
    let function = self.store.roots[start - 1];

    match function.unpack() {
      Unpacked::Accessor(name) => {
        self.positional(start, shape)?;

        let count = self.store.roots.len() - start;

        ensure! {
          count > 0,
          error::ArgumentsMinimum { actual: count, expected: 1usize },
        }

        self.store.roots.remove(start - 1);

        let receiver = self.store.roots[start - 1];

        if self.store.kind(receiver) == Kind::Host {
          self.invoke_host(start, name, true)?;
          return Ok(None);
        }

        self.store.roots[start - 1] = self.access(receiver, name)?;

        if count == 1 {
          Ok(None)
        } else {
          self.prepare(start, None, base)
        }
      }
      Unpacked::Function(index) => {
        self.positional(start, shape)?;

        let native = self.store.functions[index].1.clone();

        let value = self.scope(|scope| {
          let arguments = scope.handles(start);

          let value = native.call(scope, &arguments)?;

          Ok(scope.resolve(value))
        })?;

        self.store.roots.truncate(start - 1);
        self.store.roots.push(value);

        Ok(None)
      }
      Unpacked::Object(address)
        if let Object::Closure { prototype, .. } =
          self.store.heap.get(address) =>
      {
        self.enter(prototype, start, shape, base)
      }
      Unpacked::Structure(index) => {
        let structure = &self.store.structures[index];

        ensure! {
          !structure.fields.is_empty(),
          error::NoConstructor { name: &structure.name },
        }

        self.enter(structure.constructor.unwrap(), start, shape, base)
      }
      _ => Err(self.store.kind_error(Kind::Function, function)),
    }
  }

  pub(crate) fn raised(&mut self, value: Value) -> Error {
    let message = match value.unpack() {
      Unpacked::Object(address)
        if let Object::Instance {
          fields,
          structure: Self::ERROR,
        } = self.store.heap.get(address) =>
      {
        match self.store.string_value(fields[0]) {
          None => self.store.excerpt(fields[0], false),
          Some(message) => message.into(),
        }
      }
      _ => format!("uncaught {}", self.store.excerpt(value, true)),
    };

    Error::Raised {
      diagnostic: None,
      message,
      value: self.store.root(value),
    }
  }

  pub fn raw_function(
    &mut self,
    name: &str,
    function: impl for<'scope, 'env> Fn(
      &mut Scope<'scope, 'env>,
      &[Handle<'scope>],
    ) -> Result<Handle<'scope>>
    + 'static,
  ) -> Result {
    self.define(name, Value::function(self.store.functions.next()))?;

    self.store.functions.push((
      name.into(),
      Native::new(move |scope, arguments| {
        scope.host(|scope| function(scope, arguments))
      }),
    ));

    self.tape.record(|| Entry::Function(name.into()))
  }

  pub(crate) fn read(&self, place: Place) -> Value {
    let value = match place {
      Place::Capture { capture, closure } => {
        match self.store.heap.get(self.store.roots[closure].address()) {
          Object::Closure { captures, .. } => captures[capture.index()],
          _ => unreachable!("functions that capture are closures"),
        }
      }
      Place::Root(index) => self.store.roots[index],
    };

    match value.unpack() {
      Unpacked::Object(address)
        if let Object::Cell(value) = self.store.heap.get(address) =>
      {
        value
      }
      _ => value,
    }
  }

  pub(crate) fn read_line(&mut self) -> Result<Option<String>> {
    match self.tape.play().transpose()? {
      None => {}
      Some(Entry::Input(line)) => return Ok(line),
      Some(_) => return Err(error::Diverged.build()),
    }

    let mut line = String::new();

    let count = self.input.read_line(&mut line).context(error::Input)?;

    let line = (count > 0).then(|| {
      let line = line.strip_suffix('\n').unwrap_or(&line);

      line.strip_suffix('\r').unwrap_or(line).to_string()
    });

    if !self.tape.is_inside() {
      self.tape.record(|| Entry::Input(line.clone()))?;
    }

    Ok(line)
  }

  pub fn record(
    &mut self,
    recorder: impl FnMut(Entry) -> io::Result<()> + 'static,
  ) -> Result {
    self.tape = Tape::Record(Recorder::new(recorder));

    for class in &self.classes {
      self.tape.record(|| class.entry())?;
    }

    let functions = self.host.iter().filter(|(_, index)| {
      matches!(self.store.globals[**index].unpack(), Unpacked::Function(_))
    });

    for (name, _) in functions {
      self.tape.record(|| Entry::Function(name.clone()))?;
    }

    Ok(())
  }

  pub(crate) fn record_host(
    &mut self,
    f: impl FnOnce(&Self) -> Result<Option<Entry>>,
  ) -> Result {
    if self.depth > 0
      || self.tape.is_inside()
      || !matches!(self.tape, Tape::Record(_))
    {
      return Ok(());
    }

    let Some(entry) = f(self)? else {
      return Ok(());
    };

    let loans = self
      .loans
      .iter()
      .map(|loan| (self.store.name(loan.name).into(), loan.class.index()))
      .collect();

    let memory = self.store.memory.checked_mul(size_of::<u64>());

    let Tape::Record(recorder) = &mut self.tape else {
      return Ok(());
    };

    recorder.limits(self.store.meter.fuel.get(), memory)?;
    recorder.loans(loans)?;
    recorder.record(entry)
  }

  fn reexpand(
    &mut self,
    changed: &[Rc<Transformer>],
    defined: &BTreeSet<GlobalId>,
  ) -> Result<Vec<Program>> {
    let users = self.modules.users(changed, defined);

    let mut programs = Vec::new();

    for (script, definition) in users {
      if !self.is_current(&script, &definition) {
        continue;
      }

      let namespace = self.modules.namespace(&script.origin)?.clone();

      let module = Module {
        comments: Vec::new(),
        data: vec![definition.datum],
      };

      programs.push(self.compile_module(&script, &module, namespace, &[])?);
    }

    Ok(programs)
  }

  pub fn register<T: 'static>(&mut self, host_type: HostType<T>) -> Result {
    let HostType { members, name, .. } = host_type;

    let id = TypeId::of::<T>();

    ensure! {
      self.class(id).is_none(),
      error::DuplicateType { name },
    }

    let mut class = Class {
      members: BTreeMap::new(),
      name,
      type_id: Some(id),
    };

    for (name, member) in members {
      let member = member.resolve(|(type_id, type_name)| {
        if type_id == id {
          Ok(self.classes.next())
        } else {
          self
            .class(type_id)
            .context(error::UnregisteredType { name: type_name })
        }
      })?;

      ensure! {
        !class.members.contains_key(&name),
        error::DuplicateMember { class: class.name, name },
      }

      class.members.insert(name, member);
    }

    self.tape.record(|| class.entry())?;

    self.classes.push(Rc::new(class));

    Ok(())
  }

  pub(crate) fn replay_loans(&mut self, loans: Vec<(String, usize)>) -> Result {
    self.loans.clear();

    for (name, class) in loans {
      self.slot(&name)?;

      let name = self.store.intern(&name);

      self.loans.push(Loan {
        class: ClassId::new(class),
        name,
        value: None,
      });
    }

    Ok(())
  }

  pub(crate) fn replay_type(
    &mut self,
    members: Vec<(String, Shape)>,
    name: String,
  ) {
    let native = || Native::new(|_, _| Err(error::Unavailable.build()));

    let members = members
      .into_iter()
      .map(|(name, shape)| {
        let member = match shape {
          Shape::Field => Member::Field {
            get: native(),
            set: native(),
          },
          Shape::Method => Member::Method(native()),
          Shape::Object(class) => Member::Object {
            class: ClassId::new(class),
            projection: Projection::new(|value| value),
          },
        };

        (name, member)
      })
      .collect();

    self.classes.push(Rc::new(Class {
      members,
      name,
      type_id: None,
    }));
  }

  fn restartable(calls: &[Call], index: usize) -> Result<&Call> {
    calls
      .get(index)
      .filter(|call| call.restartable)
      .context(error::NotRestartable)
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

      self.store.roots.truncate(height);

      let value = self.error_value(&error);

      self.store.roots.push(value);

      self.caught = Some((self.store.root(value), error));

      frame.position = target;
    }
  }

  fn retry(&mut self, call: &Call, depth: usize) -> Result<Resumption> {
    let Frame {
      base, prototype, ..
    } = call.frame;

    let prototype = &self.store.prototypes[prototype];

    let inputs = self.store.inputs.get(base).unwrap();

    let (arguments, values): (Vec<Argument>, Vec<Value>) =
      iter::repeat_n(Argument::Positional, prototype.positional)
        .chain(prototype.rest.then_some(Argument::Spread))
        .chain(
          prototype
            .labels
            .iter()
            .map(|(name, _)| Argument::Label(*name)),
        )
        .zip(inputs.iter().copied())
        .filter(|(_, value)| *value != Value::UNDEFINED)
        .unzip();

    let function = call.global.map_or(self.store.roots[base - 1], |global| {
      self.store.globals[global]
    });

    let height = self.store.roots.len();

    self.store.roots.push(function);
    self.store.roots.extend(values);

    let shape = CallShape {
      arguments,
      name: None,
    };

    match self.prepare(height + 1, Some(&shape), Some(base)) {
      Err(error) => {
        self.store.roots.truncate(height);
        Err(error)
      }
      Ok(None) => {
        let value = self.store.pop();
        Ok(self.finish(call, value, depth))
      }
      Ok(Some(frame)) => {
        self.frames.truncate(call.index);
        Ok(Resumption::Continue(frame))
      }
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

  pub fn scope<'env, T>(
    &mut self,
    f: impl for<'scope> FnOnce(&mut Scope<'scope, 'env>) -> T,
  ) -> T {
    f(&mut Scope {
      environment: PhantomData,
      loans: self.loans.len(),
      roots: self.store.roots.len(),
      vm: self,
    })
  }

  pub(crate) fn slot(&mut self, name: &str) -> Result<Value> {
    let index = self.store.intern(name);

    let slot = Value::slot(index);

    ensure! {
      self.loans.iter().all(|loan| loan.name != index),
      error::AlreadyLent { name },
    }

    if self.host.get(name).map(|index| self.store.globals[*index]) != Some(slot)
    {
      self.define(name, slot)?;
    }

    Ok(slot)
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

  pub fn steps(&self) -> u64 {
    self.tracer.as_ref().map_or(0, |tracer| tracer.steps)
  }

  #[cfg(test)]
  pub(crate) fn stress() -> Self {
    Self::with_config(Config {
      stress: true,
      ..Config::default()
    })
  }

  #[cold]
  fn tick(&mut self) -> Result {
    self.store.meter.spend(1)?;

    self.ticks = self.ticks.wrapping_add(1);

    if !self.ticks.is_multiple_of(Self::POLL) {
      return Ok(());
    }

    self.checkpoint()
  }

  fn trace(&self, frame: &Frame) -> Vec<Note> {
    let mut calls = self.callers(frame).zip(self.callers(frame).skip(1)).map(
      |(callee, caller)| {
        (
          callee.prototype,
          caller.prototype,
          caller.position.previous(),
        )
      },
    );

    let mut traced = calls.by_ref().take(Self::MAX_CALLS).collect::<Vec<(
      PrototypeId,
      PrototypeId,
      Address,
    )>>();

    traced.dedup();

    let more = calls.next().map(|_| Note::More);

    traced
      .into_iter()
      .map(|(callee, caller, position)| {
        let Prototype { script, spans, .. } =
          self.store.prototypes[caller].as_ref();

        Note::Call {
          function: self.store.prototypes[callee].name.clone(),
          name: script.name.clone(),
          source: script.text.clone(),
          span: spans[position],
        }
      })
      .chain(more)
      .collect()
  }

  #[cfg(feature = "jit")]
  pub(crate) fn try_leaf(
    &mut self,
    instruction: Instruction,
    window: &[Value],
    left: Value,
    right: Value,
  ) -> Option<Value> {
    match instruction {
      Instruction::Access(name) => {
        if self.store.kind(left) == Kind::Host {
          None
        } else {
          self.store.access(left, name).ok()
        }
      }
      Instruction::Binary { operator, .. }
      | Instruction::JumpUnless { operator, .. } => {
        if self.store.heap.is_full(Header::Integer.size()) {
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

        self.store.binary(operator, left, right).ok()
      }
      Instruction::Cell(_) => self.store.try_allocate(Object::Cell(left)),
      Instruction::Closure(id) => {
        let (closure, locals) = window.split_first().unwrap();

        let prototype = self.store.prototypes[id].clone();

        let captures = self.store.captures(&prototype, *closure, locals);

        self.store.try_allocate(Object::Closure {
          captures: &captures,
          prototype: id,
        })
      }
      Instruction::Instance(structure) => {
        let count = self.store.structures[structure].fields.len();

        self.store.try_allocate(Object::Instance {
          fields: &window[window.len() - count..],
          structure,
        })
      }
      Instruction::Intrinsic { intrinsic, .. } => {
        if self.store.heap.is_full(Header::Pair.size()) {
          return None;
        }

        self.store.intrinsic(intrinsic, left, right).ok()
      }
      Instruction::IsList => {
        Some(Value::boolean(self.store.kind(left) == Kind::List))
      }
      Instruction::IsMap => {
        Some(Value::boolean(self.store.kind(left) == Kind::Map))
      }
      Instruction::List(count) => {
        if self.store.heap.is_full(count * Header::Pair.size()) {
          return None;
        }

        Some(self.store.list(&window[window.len() - count..]))
      }
      Instruction::StoreCapture(_) | Instruction::StoreCell(_) => {
        self.store.heap.set_cell(left.address(), right);

        Some(Value::NIL)
      }
      Instruction::Test(structure) => {
        Some(Value::boolean(self.store.is_instance(left, structure)))
      }
      _ => unreachable!("{instruction:?} is not a leaf"),
    }
  }

  fn variables(&self, frame: &Frame) -> Vec<Variable> {
    let prototype = &self.store.prototypes[frame.prototype];

    let position = frame.position.previous().index();

    let mut locals = prototype
      .variables
      .iter()
      .filter(|local| {
        (local.start.index()..local.end.index()).contains(&position)
      })
      .collect::<Vec<&Local>>();

    locals.sort_by_key(|local| cmp::Reverse(local.slot.index()));

    let captured = prototype.free.iter().enumerate().map(|(index, name)| {
      (
        *name,
        Place::Capture {
          capture: CaptureId::new(index),
          closure: frame.base - 1,
        },
      )
    });

    let mut names = BTreeSet::new();

    let mut variables = locals
      .into_iter()
      .map(|local| (local.name, Place::Root(frame.base + local.slot.index())))
      .chain(captured)
      .filter(|(name, _)| names.insert(name.index()))
      .filter_map(|(name, place)| {
        let value = self.read(place);

        (value != Value::UNDEFINED).then(|| Variable {
          name: self.store.name(name).into(),
          place,
          value: self.store.excerpt(value, true),
        })
      })
      .collect::<Vec<Variable>>();

    variables.sort_by(|a, b| a.name.cmp(&b.name));

    variables
  }

  pub fn with_config(config: Config) -> Self {
    #[cfg_attr(not(feature = "jit"), expect(unused_variables))]
    let Config {
      nursery,
      stress,
      threshold,
    } = config;

    let mut vm = Self {
      aborted: false,
      builtins: BTreeMap::new(),
      busy: false,
      caught: None,
      classes: Table::default(),
      depth: 0,
      frames: Vec::new(),
      global_names: Table::default(),
      handlers: Vec::new(),
      host: BTreeMap::new(),
      input: Box::new(io::empty()),
      loans: Vec::new(),
      metered: false,
      modules: Modules::default(),
      monitor: None,
      origins: Vec::new(),
      output: Box::new(io::stdout()),
      store: Store::new(stress, nursery),
      tape: Tape::Off,
      ticks: 0,
      #[cfg(feature = "jit")]
      tier: Tier::new(threshold),
      tracer: None,
    };

    Library::load(&mut vm);

    vm
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[cfg_attr(miri, ignore)]
  #[test]
  fn errors_from_other_vms() {
    let mut vm = Vm::stress();

    vm.function("foo", || {
      Vm::stress().scope(|scope| scope.run("bar", "(raise [1])").map(|_| ()))
    })
    .unwrap();

    vm.scope(|scope| {
      let value = scope.run("baz", "(try (foo) (catch e => e))").unwrap();

      assert_eq!(scope.display(value), "(Error \"bar:1:1: uncaught [1]\")");
    });
  }

  #[test]
  fn functions() {
    let mut vm = Vm::stress();

    vm.function("answer", || 42).unwrap();
    vm.function("join", |a: String, b: String| a + &b).unwrap();
    vm.function("parse", |s: String| s.parse::<i64>()).unwrap();

    vm.raw_function("apply", |scope, arguments| {
      let [function, argument] = crate::arguments(arguments)?;

      scope.call(function, &[argument])
    })
    .unwrap();

    vm.scope(|scope| {
      let answer = scope.global("answer").unwrap();
      let join = scope.global("join").unwrap();
      let parse = scope.global("parse").unwrap();
      let apply = scope.global("apply").unwrap();

      let foo = scope.value("foo").unwrap();
      let bar = scope.value("bar").unwrap();
      let number = scope.value("42").unwrap();

      let result = scope.call(answer, &[]).unwrap();
      assert_eq!(scope.extract::<i64>(result).unwrap(), 42);

      let result = scope.call(join, &[foo, bar]).unwrap();
      assert_eq!(scope.extract::<String>(result).unwrap(), "foobar");

      let result = scope.call(apply, &[parse, number]).unwrap();
      assert_eq!(scope.extract::<i64>(result).unwrap(), 42);

      assert_eq!(
        scope.call(apply, &[parse, foo]).unwrap_err().to_string(),
        "invalid digit found in string"
      );

      assert_eq!(
        scope.call(apply, &[join, foo]).unwrap_err().to_string(),
        "expected 2 arguments, found 1"
      );

      assert_eq!(
        scope.call(foo, &[]).unwrap_err().to_string(),
        "expected function, found string"
      );
    });
  }

  #[cfg_attr(miri, ignore)]
  #[test]
  fn hosts_do_not_change_the_prelude() {
    let mut vm = Vm::stress();

    vm.function("reverse", || 1).unwrap();

    vm.scope(|scope| {
      let value = scope.run("foo", "[(map [1 2] -) (reverse)]").unwrap();

      assert_eq!(scope.display(value), "[[-1 -2] 1]");
    });
  }

  #[cfg_attr(miri, ignore)]
  #[test]
  fn limits_do_not_apply_to_the_prelude() {
    #[track_caller]
    fn case(configure: impl FnOnce(&mut Vm), expected: &str) {
      let mut vm = Vm::new();

      configure(&mut vm);

      vm.scope(|scope| {
        assert_eq!(
          scope.run("foo", "(string 1)").unwrap_err().to_string(),
          expected
        );
      });
    }

    case(|vm| vm.fuel(Some(0)), "out of fuel");
    case(|vm| vm.memory(Some(0)), "out of memory");
  }

  #[test]
  fn names() {
    let mut vm = Vm::stress();

    vm.function("foo", || ()).unwrap();

    assert_eq!(
      vm.function("foo", || ()).unwrap_err().to_string(),
      "`foo` is already defined"
    );

    vm.scope(|scope| {
      assert_eq!(
        scope.global("bar").unwrap_err().to_string(),
        "`bar` is not defined"
      );
    });
  }
}
