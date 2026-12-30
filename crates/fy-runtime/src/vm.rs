use super::*;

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
  const MARGIN: usize = 1 << 12;

  const MAX_DEPTH: usize = 64;

  pub(crate) const MAX_FRAMES: usize = 1 << 18;

  pub(crate) const MAX_ROOTS: usize = 1 << 22;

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
      self.store.meter.progress.work.set(0);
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
    outer: &[Outer],
  ) -> Result<Program> {
    let module = fy_syntax::parse(name, source)
      .map_err(|diagnostics| error::Syntax { diagnostics }.build())?;

    let script = Rc::new(Script {
      name: name.into(),
      origin,
      text: source.into(),
    });

    self.compile_module(&script, &module, namespace, outer)
  }

  pub(crate) fn compile_module(
    &mut self,
    script: &Rc<Script>,
    module: &Module,
    namespace: Namespace,
    outer: &[Outer],
  ) -> Result<Program> {
    fy_compiler::compile(script, module, namespace, outer, self).map_err(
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

      let code = prototype.code.iter().as_slice();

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

        let instruction = code[position.index()];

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
            let record = self.store.pop();

            match self.store.record_get(record, key)? {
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
          Instruction::Interpolate(count) => self.store.interpolate(count)?,
          Instruction::Intrinsic {
            intrinsic,
            left,
            right,
            to,
          } => {
            if let Some(words) = Store::intrinsic_words(intrinsic) {
              self.store.reserve(words)?;
            }

            let last = if intrinsic.arity() == 3 {
              self.store.pop()
            } else {
              Value::NIL
            };

            let right = if intrinsic.arity() > 1 {
              self.operand(right, base)
            } else {
              Value::NIL
            };

            let left = self.operand(left, base);

            let value = self.store.intrinsic(intrinsic, [left, right, last])?;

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
          Instruction::IsRecord => {
            let value = self.store.pop();
            let record = self.store.is_record(value);
            self.store.roots.push(Value::boolean(record));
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
          Instruction::JumpUnless {
            expected,
            operand,
            target,
          } => {
            if self.operand(operand, base).is_truthy() != expected {
              position = target;
            }
          }
          Instruction::JumpUnlessBinary {
            expected,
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

            if (value != Value::FALSE) != expected {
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

            let count =
              Binder::new(&mut self.store, start, Some(shape)).count();

            self.store.reserve(count * Header::Pair.size())?;

            let (items, _) =
              Binder::new(&mut self.store, start, Some(shape)).gather()?;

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
              _ => self.store.raised(value),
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

      Binder::new(&mut self.store, start, shape).bind(&prototype)?;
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

  pub(crate) fn execute(
    &mut self,
    prototype: PrototypeId,
    places: &[Place],
  ) -> Result {
    self
      .store
      .collect(Header::Cell { remembered: false }.size() * places.len());

    let height = self.store.roots.len();

    for place in places {
      let capture = self.store.share(*place);

      self.store.roots.push(capture);
    }

    self.store.collect(1 + places.len());

    let closure = self.store.heap.allocate(Object::Closure {
      captures: &self.store.roots[height..],
      prototype,
    });

    self.store.roots.push(closure);

    let result = self.apply(self.store.roots.len());

    let value = result.is_ok().then(|| self.store.pop());

    for (index, place) in places.iter().enumerate() {
      self.store.update(*place, self.store.roots[height + index]);
    }

    self.store.roots.truncate(height);

    self.store.roots.extend(value);

    result
  }

  pub(crate) fn expect_interrupt(&self) {
    self.store.meter.progress.end.set(self.tape.end());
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

  fn global_value(&self, index: GlobalId) -> Result<Value> {
    let value = self.store.globals[index];

    ensure! {
      value != Value::UNDEFINED,
      error::UsedEarly { name: self.store.name(self.global_names[index]) },
    }

    Ok(value)
  }

  pub(crate) fn host_function(&mut self, name: &str, native: Native) -> Value {
    Value::function(self.store.functions.push((
      name.into(),
      Native::new(move |scope, arguments| {
        scope.host(|scope| native.call(scope, arguments))
      }),
    )))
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
      Binder::new(&mut self.store, start, Some(shape)).positional()?;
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
        let heights =
          Verifier::heights(&self.store.structures, &prototype).unwrap();

        self.tier.compile(
          id,
          &self.store.prototypes,
          &heights,
          self.store.constants.iter().as_slice(),
        );
      }
    }

    self.tier.is_entry(frame)
  }

  pub(crate) fn load(&mut self, module: &str) -> Result<Package> {
    let undefined = || error::UndefinedModule { module }.build();

    match self.play()? {
      None => {}
      Some(Entry::Module {
        functions,
        name,
        source,
      }) if name == module => {
        let package = Package::new(module, &source.ok_or_else(undefined)?);

        return Ok(functions.iter().fold(package, |package, name| {
          package.raw_function(name, |_, _| Err(error::Unavailable.build()))
        }));
      }
      Some(_) => return Err(error::Diverged.build()),
    }

    let result = if let Some(package) = self.modules.packages.get(module) {
      Ok(package.clone())
    } else {
      let loader = self.modules.loader.clone().ok_or_else(undefined)?;

      loader(module)
        .map(|source| Package::new(module, &source))
        .map_err(|error| self.store.adopt(error))
    };

    self.tape.record(|| Entry::Module {
      functions: result
        .iter()
        .flat_map(Package::functions)
        .map(Into::into)
        .collect(),
      name: module.into(),
      source: result.as_ref().ok().map(|package| package.source().into()),
    })?;

    result
  }

  pub(crate) fn load_prelude(&mut self) {
    if !self.store.structures.is_empty() {
      return;
    }

    let state = (
      Cell::new(None),
      BTreeMap::new(),
      usize::MAX,
      false,
      Progress::default(),
    );

    let guard = Guard::new(
      self,
      state,
      |vm, (fuel, host, memory, metered, progress)| {
        mem::swap(&mut vm.store.meter.fuel, fuel);
        mem::swap(&mut vm.host, host);
        mem::swap(&mut vm.store.memory, memory);
        mem::swap(&mut vm.metered, metered);
        mem::swap(&mut vm.store.meter.progress, progress);
      },
    );

    let vm = &mut *guard.target;

    let Program {
      namespace,
      prototype,
      ..
    } = vm
      .compile_module(
        &Prelude::script().into(),
        Prelude::module(),
        Namespace::default(),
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
    let error = self.store.adopt(error);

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

    let value = self.store.error_value(&error);

    let message = match error {
      Error::Raised { message, .. } => message,
      error => error.to_string(),
    };

    let origin = Inspector::new(&self.frames, &self.store)
      .callers(frame)
      .next()
      .unwrap_or(*frame);

    let prototype = &self.store.prototypes[origin.prototype];

    let diagnostic = Diagnostic::new(
      &prototype.script.name,
      &prototype.script.text,
      prototype.spans[origin.position.previous()],
      &message,
    )
    .notes(Inspector::new(&self.frames, &self.store).trace(frame));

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
      || self.monitor.is_some()
      || matches!(self.tape, Tape::Play(_));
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

  pub fn package(&mut self, package: Package) {
    self.modules.packages.insert(package.name().into(), package);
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

    let calls = Inspector::new(&self.frames, &self.store).calls(frame, depth);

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

  pub(crate) fn play(&mut self) -> Result<Option<Entry>> {
    let entry = self.tape.play().transpose()?;

    self.expect_interrupt();

    Ok(entry)
  }

  pub fn poll(&mut self) {
    if !self.busy {
      self.monitored(|monitor, scope| monitor.poll(scope));
    }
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
        Binder::new(&mut self.store, start, shape).positional()?;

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
        Binder::new(&mut self.store, start, shape).positional()?;

        let native = self.store.functions[index].1.clone();

        let value = self.scope(|scope| {
          let value = scope.call_native(&native, start)?;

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

    self.host_function(name, Native::new(function));

    self.tape.record(|| Entry::Function(name.into()))
  }

  pub(crate) fn read_line(&mut self) -> Result<Option<String>> {
    match self.play()? {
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

    self.tape.record(|| Entry::Start {
      names: self.store.names.iter().cloned().collect(),
      seed: self.store.seed.value,
    })?;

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
  ) -> Result<bool> {
    if self.depth > 0
      || self.tape.is_inside()
      || !matches!(self.tape, Tape::Record(_))
    {
      return Ok(false);
    }

    let Some(entry) = f(self)? else {
      return Ok(false);
    };

    let loans = self
      .loans
      .iter()
      .map(|loan| (self.store.name(loan.name).into(), loan.class.index()))
      .collect();

    let memory = self.store.memory.checked_mul(size_of::<u64>());

    let Tape::Record(recorder) = &mut self.tape else {
      return Ok(false);
    };

    recorder.limits(self.store.meter.fuel.get(), memory)?;
    recorder.loans(loans)?;
    recorder.record(entry)?;

    self.store.meter.progress = Progress::default();

    Ok(true)
  }

  pub(crate) fn record_interrupt(&mut self) -> Result {
    let progress = &self.store.meter.progress;

    if !progress.interrupted.get() {
      return Ok(());
    }

    let checks = progress.checks.get();

    self.tape.record(|| Entry::Interrupt(Some(checks)))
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
        discards: Vec::new(),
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

      let value = self.store.error_value(&error);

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

  pub(crate) fn start(&mut self, names: &[String], seed: u64) -> Result {
    ensure!(self.store.structures.is_empty(), error::Diverged);

    self.store.seed = Seed::new(seed);

    for name in names {
      self.store.intern(name);
    }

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

    if prototype.script.origin.is_builtin()
      || !tracer.advance(
        self.frames.len(),
        frame.prototype,
        prototype,
        frame.position.previous(),
      )
    {
      return Ok(());
    }

    let calls = Inspector::new(&self.frames, &self.store).calls(frame, depth);

    self.monitored(|monitor, scope| monitor.stop(scope, &calls));

    Err(error::Interrupted { vm: self.store.id }.build())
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

    self.store.meter.advance()?;

    self.ticks = self.ticks.wrapping_add(1);

    if !self.ticks.is_multiple_of(Self::POLL) {
      return Ok(());
    }

    self.checkpoint()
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
  #[cfg(feature = "jit")]
  use std::panic::{self, AssertUnwindSafe};
  use {super::*, pretty_assertions::assert_eq, std::cell::RefCell};

  #[derive(Clone, Default)]
  struct Output(Rc<RefCell<Vec<u8>>>);

  impl Write for Output {
    fn flush(&mut self) -> io::Result<()> {
      Ok(())
    }

    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
      self.0.borrow_mut().write(buffer)
    }
  }

  struct Watcher(Rc<RefCell<Vec<String>>>);

  impl Monitor for Watcher {
    fn pause(&self, _: &mut Scope, _: &Error, _: &[Call]) -> Restart {
      Restart::Abort
    }

    fn poll(&self, _: &mut Scope) {}

    fn stop(&self, scope: &mut Scope, calls: &[Call]) {
      let Call {
        name,
        position: (line, _),
        variables,
        ..
      } = &calls[0];

      let variables = variables
        .iter()
        .map(|Variable { name, value, .. }| format!("{name}={value}"))
        .collect::<Vec<String>>()
        .join(" ");

      scope
        .evaluate(Context::Call(&calls[0]), "bar", "(define x 5)")
        .unwrap();

      self
        .0
        .borrow_mut()
        .push(format!("{name}:{line} {variables}"));
    }
  }

  struct Debugger<F>(RefCell<F>);

  impl<F: FnMut(&mut Scope, Option<(&Error, &[Call])>) -> Restart> Monitor
    for Debugger<F>
  {
    fn pause(
      &self,
      scope: &mut Scope,
      error: &Error,
      calls: &[Call],
    ) -> Restart {
      self.0.borrow_mut()(scope, Some((error, calls)))
    }

    fn poll(&self, scope: &mut Scope) {
      self.0.borrow_mut()(scope, None);
    }
  }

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
    assert_eq!(vm.store.roots, []);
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
    assert_eq!(vm.store.roots, []);
  }

  fn record(
    source: &str,
    configure: impl FnOnce(&mut Vm),
  ) -> (Vec<Entry>, Result<String, String>) {
    let mut vm = Vm::stress();

    vm.output(io::sink());

    configure(&mut vm);

    let entries = Rc::new(RefCell::new(Vec::new()));

    let recorded = entries.clone();

    vm.record(move |entry| {
      recorded.borrow_mut().push(entry);
      Ok(())
    })
    .unwrap();

    let result = vm.scope(|scope| {
      scope
        .run("foo", source)
        .map(|value| scope.display(value))
        .map_err(|error| error.to_string())
    });

    (entries.take(), result)
  }

  fn replay(
    entries: &[Entry],
    target: Option<u64>,
  ) -> (Result<(), String>, u64, Vec<String>) {
    let mut vm = Vm::stress();

    vm.output(io::sink());

    let stops = Rc::new(RefCell::new(Vec::new()));

    vm.attach(Watcher(stops.clone()));

    let result = vm
      .scope(|scope| scope.replay(entries.iter().cloned(), target))
      .map_err(|error| error.to_string());

    (result, vm.steps(), stops.take())
  }

  fn run(
    source: &str,
    mut pause: impl FnMut(&mut Scope, &Error, &[Call]) -> Restart + 'static,
  ) -> Result<String, String> {
    let mut vm = Vm::stress();

    vm.attach(Debugger(RefCell::new(
      move |scope: &mut Scope, paused: Option<(&Error, &[Call])>| match paused {
        None => Restart::Abort,
        Some((error, calls)) => pause(scope, error, calls),
      },
    )));

    let result = vm.scope(|scope| {
      scope.run("foo", source).map(|value| scope.display(value))
    });

    assert!(vm.frames.is_empty());
    assert_eq!(vm.store.roots, []);

    result.map_err(|error| error.to_string())
  }

  #[cfg_attr(miri, ignore)]
  #[test]
  fn abort() {
    let count = Rc::new(Cell::new(0));

    let pauses = count.clone();

    assert_eq!(
      run(
        "(define (f) (+ 1 nil)) (define (g) (f) 1) (g)",
        move |_, _, _| {
          pauses.update(|count| count + 1);
          Restart::Abort
        }
      ),
      Err("foo:1:13: expected number, found nil".into())
    );

    assert_eq!(count.get(), 1);
  }

  #[cfg_attr(miri, ignore)]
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
    case("(let (x 1) (put {} x (begin (set! x 5) x)))", "{1: 5}");
    case("(let (x 1) (get {} (begin (set! x 5) x) x))", "5");
    case("(let (f put) (f {} 1 2))", "{1: 2}");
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

  #[cfg_attr(miri, ignore)]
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

  #[cfg(feature = "jit")]
  #[cfg_attr(miri, ignore)]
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

  #[cfg_attr(miri, ignore)]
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

  #[cfg_attr(miri, ignore)]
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

  #[cfg_attr(miri, ignore)]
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

  #[cfg(feature = "jit")]
  #[cfg_attr(miri, ignore)]
  #[test]
  fn compiled_allocation() {
    let run = |nursery, threshold| {
      let mut vm = Vm::with_config(Config {
        nursery,
        threshold,
        ..Config::default()
      });

      vm.scope(|scope| {
        let value = scope
          .run(
            "foo",
            "(struct Foo a b)
             (define (foo n)
               (define total 0)
               (define last nil)
               (define (bar step) (set! total (+ total step)) [step total])
               (let loop (n n kept [])
                 (if (= n 0)
                   [total last kept]
                   (begin
                     (set! last (bar n))
                     (loop
                       (- n 1)
                       (if (= (mod n 50) 0)
                         (cons (Foo last (fn () n)) kept)
                         kept))))))
             (match (foo 200)
               [total last kept] =>
                 [total last (map kept (fn (foo) [foo.a (foo.b)]))])",
          )
          .unwrap();

        scope.display(value)
      })
    };

    let expected = "[20100 [1 20100] [[[50 18875] 50] [[100 15150] 100] \
                    [[150 8925] 150] [[200 200] 200]]]";

    assert_eq!(run(Heap::NURSERY, None), expected);
    assert_eq!(run(1 << 6, Some(0)), expected);
  }

  #[cfg(feature = "jit")]
  #[cfg_attr(miri, ignore)]
  #[test]
  fn compiled_arithmetic() {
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

  #[cfg_attr(miri, ignore)]
  #[test]
  fn control() {
    case(
      "(let (f (fn (x y) [(and (= x 1) y) (or (not (= x 1)) y)])) [(f 1 2) (f 2 2)])",
      "[[2 2] [false true]]",
    );
    case(
      "(let (x 1) (match x y => (begin (set! x 2) [x y])))",
      "[2 1]",
    );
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

  #[cfg_attr(miri, ignore)]
  #[test]
  fn divergence() {
    #[track_caller]
    fn case(entries: &[Entry], expected: &str) {
      let run = |source: &str| Entry::Run {
        module: None,
        name: "foo".into(),
        source: source.into(),
      };

      let entries = iter::once(Entry::Function("f".into()))
        .chain([run("(f)")])
        .chain(entries.iter().cloned())
        .collect::<Vec<Entry>>();

      assert_eq!(replay(&entries, None).0, Err(expected.into()));
    }

    case(&[], "the recording ends here");
    case(
      &[Entry::Input(None)],
      "the program doesn't match its recording",
    );
    case(
      &[Entry::Return(Plain::Nil), Entry::Return(Plain::Nil)],
      "the program doesn't match its recording",
    );

    let entries = [
      Entry::Limits {
        fuel: None,
        memory: Some(1 << 16),
      },
      Entry::Run {
        module: None,
        name: "foo".into(),
        source: "(define foo []) (while true (set! foo [foo foo]))".into(),
      },
      Entry::Interrupt(Some(u64::MAX)),
    ];

    assert_eq!(replay(&entries, None).0, Err("out of memory".into()));
  }

  #[cfg_attr(miri, ignore)]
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

  #[cfg_attr(miri, ignore)]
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

  #[cfg_attr(miri, ignore)]
  #[test]
  fn limits_of_other_vms() {
    #[track_caller]
    fn case(limit: fn(&mut Vm), interrupted: bool, expected: &str) {
      let exhaust = move || {
        let mut vm = Vm::new();

        limit(&mut vm);

        let interrupt = Interrupt::default();

        if interrupted {
          interrupt.trigger();
        }

        vm.scope(|scope| {
          scope.interruptible(&interrupt, |scope| {
            scope
              .run("foo", "(define foo []) (while true (set! foo [foo foo]))")
              .map(|_| String::new())
          })
        })
      };

      let mut vm = Vm::new();

      vm.function("foo", move || exhaust().map(|_| ())).unwrap();

      vm.loader(move |_| exhaust());

      vm.scope(|scope| {
        let value = scope
          .run("bar", "(try (foo) (catch (Error message) => message))")
          .unwrap();

        assert_eq!(scope.display(value), format!("\"{expected}\""));

        assert_eq!(
          scope.run("bar", "(import baz)").unwrap_err().to_string(),
          format!("bar:1:9: {expected}")
        );
      });
    }

    case(|vm| vm.fuel(Some(100)), false, "out of fuel");
    case(|vm| vm.memory(Some(1 << 16)), false, "out of memory");
    case(|_| {}, true, "interrupted");
  }

  #[cfg_attr(miri, ignore)]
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

  #[cfg_attr(miri, ignore)]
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

  #[cfg_attr(miri, ignore)]
  #[test]
  fn failures_change_nothing() {
    let mut vm = Vm::stress();

    vm.scope(|scope| {
      scope
        .run("foo", "(macro (m) 1) (define (f) (m)) (define (g) (m))")
        .unwrap();

      scope
        .run("foo", "(macro (m a) a) (define (f) (m 1))")
        .map(|_| ())
        .unwrap_err();

      scope.run("foo", "(macro (m) 2)").unwrap();

      let value = scope.run("foo", "[(f) (g) (m)]").unwrap();

      assert_eq!(scope.display(value), "[2 2 2]");
    });
  }

  #[cfg_attr(miri, ignore)]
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

  #[cfg_attr(miri, ignore)]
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

  #[cfg_attr(miri, ignore)]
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
  fn functions_are_keys() {
    case(
      "(define fs (map (range 0 40) (fn (i) (fn () i))))
       (define m (fold fs {} (fn (m f) (put m f (f)))))
       (= (map fs (fn (f) (get m f))) (range 0 40))",
      "true",
    );
  }

  #[cfg_attr(miri, ignore)]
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

  #[cfg_attr(miri, ignore)]
  #[test]
  fn hosts() {
    let mut vm = Vm::stress();

    vm.raw_function("f", |scope, _| {
      let read = scope.global("read-line")?;

      scope.call(read, &[])
    })
    .unwrap();

    vm.raw_function("g", |scope, _| {
      let raise = scope.global("raise")?;

      let value = scope.value(vec![1])?;

      scope.call(raise, &[value])
    })
    .unwrap();

    vm.input(io::Cursor::new("foo"));

    let output = Output::default();

    vm.output(output.clone());

    let entries = Rc::new(RefCell::new(Vec::new()));

    let recorded = entries.clone();

    vm.record(move |entry| {
      recorded.borrow_mut().push(entry);
      Ok(())
    })
    .unwrap();

    vm.scope(|scope| {
      scope
        .run(
          "foo",
          "(struct Foo a: (print (f)) b: (print (try (g) (catch e => e))))",
        )
        .unwrap();

      let function = scope.global("Foo").unwrap();

      scope.call(function, &[]).unwrap();
    });

    let mut vm = Vm::stress();

    let replayed = Output::default();

    vm.output(replayed.clone());

    vm.scope(|scope| scope.replay(entries.take(), None))
      .unwrap();

    for output in [output, replayed] {
      assert_eq!(String::from_utf8(output.0.take()).unwrap(), "foo\n[1]\n");
    }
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

  #[cfg_attr(miri, ignore)]
  #[test]
  fn interrupts() {
    let interrupt = Interrupt::default();

    interrupt.trigger();

    let mut vm = Vm::new();

    vm.scope(|scope| {
      assert_eq!(
        scope
          .interruptible(&interrupt, |scope| {
            scope
              .run("foo", "(try (while true) (catch _ => 1))")
              .map(|_| ())
          })
          .unwrap_err()
          .to_string(),
        "interrupted"
      );
    });

    assert!(!vm.metered);
  }

  #[cfg_attr(miri, ignore)]
  #[test]
  fn interrupts_stop_single_steps() {
    let interrupt = Interrupt::default();

    let mut vm = Vm::new();

    vm.scope(|scope| {
      let value = scope
        .run(
          "foo",
          "(let loop (n 20 x [1]) (if (= n 0) x (loop (- n 1) [x x])))",
        )
        .unwrap();

      interrupt.trigger();

      let string = scope.global("string").unwrap();

      assert_eq!(
        scope
          .interruptible(&interrupt, |scope| scope.call(string, &[value]))
          .unwrap_err()
          .to_string(),
        "interrupted"
      );
    });
  }

  #[cfg_attr(miri, ignore)]
  #[test]
  fn invalid_restarts() {
    let mut errors = Vec::new();

    assert_eq!(
      run(
        "(define (f x) (+ x nil)) (define (g) (f 1) 1) (g)",
        move |scope, error, calls| {
          errors.push(error.to_string());

          match errors.len() {
            1 => Restart::Retry(2),
            2 => Restart::Retry(3),
            3 => {
              scope.run("bar", "(define (f) 1)").unwrap();
              Restart::Retry(0)
            }
            _ => {
              assert_eq!(calls.len(), 3);

              assert_eq!(
                errors[1..],
                [
                  "only a call to a function can be retried or returned from",
                  "only a call to a function can be retried or returned from",
                  "expected 0 arguments, found 1",
                ]
              );

              Restart::Abort
            }
          }
        }
      ),
      Err("foo:1:15: expected number, found nil".into())
    );
  }

  #[cfg_attr(miri, ignore)]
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

  #[cfg(feature = "jit")]
  #[cfg_attr(miri, ignore)]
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
        .store
        .prototypes
        .position(|prototype| prototype.name == "foo")
        .unwrap();

      assert_eq!(vm.tier.jit().is_compiled(foo), expected);
    }

    case(1, true);
    case(50, true);
    case(500, false);
  }

  #[cfg_attr(miri, ignore)]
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

  #[cfg_attr(miri, ignore)]
  #[test]
  fn loans() {
    struct Foo {
      bar: Bar,
      count: i64,
    }

    struct Bar {
      title: String,
    }

    let mut vm = Vm::stress();

    vm.function("g", || 5).unwrap();

    vm.register(
      HostType::<Bar>::new("Bar").field("title", |bar| &mut bar.title),
    )
    .unwrap();

    let entries = Rc::new(RefCell::new(Vec::new()));

    let recorded = entries.clone();

    vm.record(move |entry| {
      recorded.borrow_mut().push(entry);
      Ok(())
    })
    .unwrap();

    vm.register(
      HostType::<Foo>::new("Foo")
        .field("count", |foo| &mut foo.count)
        .method("add", |foo: &mut Foo, n: i64| {
          foo.count += n;
          foo.count
        })
        .object("bar", |foo| &mut foo.bar)
        .raw_method("nested", |_, scope, _| {
          let function = scope.global("g")?;
          scope.call(function, &[])
        })
        .raw_method("title", |_, scope, _| scope.global("bar")),
    )
    .unwrap();

    vm.loader(|_| {
      Ok(
        "(define (tick foo) (set! foo.count 0) foo.count) (export tick)".into(),
      )
    });

    let output = Output::default();

    vm.output(output.clone());

    let (mut foo, mut bar) = (
      Foo {
        bar: Bar {
          title: "foo".into(),
        },
        count: 1,
      },
      Bar {
        title: "bar".into(),
      },
    );

    let tick = vm.scope(|scope| {
      let tick = scope
        .run(
          "foo",
          "(import host/foo)
           (import m)
           (define (update n)
             (print foo.count (foo.add n) foo.count (foo.nested))
             (set! foo.bar.title \"{foo.bar.title}!\")
             (print foo.bar.title foo.bar (.count foo))
             (let (bar (foo.title)) (print bar.title))
             (print (try (foo.add nil) (catch e => e.message)))
             (print (try foo.baz (catch e => e.message))))
           (define (spin) (while true))
           m.tick",
        )
        .unwrap();

      scope.root(tick)
    });

    vm.scope(|scope| {
      let update = scope.global("update").unwrap();

      let one = scope.value(1).unwrap();

      scope.call(update, &[one]).map(|_| ()).unwrap_err();

      scope.lend("foo", &mut foo).unwrap();

      let handle = scope.lend("bar", &mut bar).unwrap();

      scope.get(handle, "title").unwrap();

      scope.call(update, &[one]).unwrap();

      let g = scope.global("g").unwrap();

      scope.call(g, &[]).unwrap();

      let print = scope.global("print").unwrap();

      scope.call(print, &[handle]).unwrap();
    });

    vm.scope(|scope| {
      let foo = scope.lend("foo", &mut foo).unwrap();

      let tick = scope.handle(&tick);

      scope.call(tick, &[foo]).unwrap();
    });

    vm.fuel(Some(10));
    vm.memory(Some(1 << 20));

    vm.scope(|scope| {
      let spin = scope.global("spin").unwrap();

      assert_eq!(
        scope.call(spin, &[]).unwrap_err().to_string(),
        "out of fuel"
      );
    });

    vm.fuel(None);

    vm.scope(|scope| {
      scope
        .evaluate(Context::Module("m"), "bar", "(print (tick 1))")
        .map(|_| ())
        .unwrap_err();

      scope.run("bar", "(print 2)").unwrap();

      let function = scope.run("bar", "(fn () 1)").unwrap();

      assert_eq!(
        scope.call(function, &[]).unwrap_err().to_string(),
        "a call to a function without a name can't be recorded"
      );
    });

    let mut vm = Vm::stress();

    let replayed = Output::default();

    vm.output(replayed.clone());

    vm.scope(|scope| scope.replay(entries.take(), None))
      .unwrap();

    let [output, replayed] = [output, replayed]
      .map(|output| String::from_utf8(output.0.take()).unwrap());

    assert_eq!(replayed, output);

    assert_eq!(
      output,
      "1 2 2 5
foo! foo.bar 2
bar
expected integer, found nil
`Foo` has no field or method `baz`
bar
2
"
    );
  }

  #[cfg_attr(miri, ignore)]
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

  #[cfg_attr(miri, ignore)]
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

  #[cfg_attr(miri, ignore)]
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

  #[cfg_attr(miri, ignore)]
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

  #[cfg_attr(miri, ignore)]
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

      assert!(scope.vm.store.heap.size() <= scope.vm.store.memory);
    });
  }

  #[cfg_attr(miri, ignore)]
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

  #[cfg_attr(miri, ignore)]
  #[test]
  fn modules_can_change_while_paused() {
    let mut vm = Vm::stress();

    vm.loader(|_| {
      Ok("(define (f) (g)) (define (g) (+ 1 nil)) (export f)".into())
    });

    vm.attach(Debugger(RefCell::new(
      |scope: &mut Scope, paused: Option<(&Error, &[Call])>| {
        if let Some((_, [call, ..])) = paused {
          scope
            .evaluate(Context::Call(call), "bar", "(define (g) 2)")
            .unwrap();
        }

        Restart::Retry(0)
      },
    )));

    vm.scope(|scope| {
      let value = scope.run("foo", "(import m) (m.f)").unwrap();

      assert_eq!(scope.extract::<i64>(value).unwrap(), 2);

      scope
        .evaluate(Context::Module("m"), "bar", "(define (f) 3)")
        .unwrap();

      let value = scope.run("foo", "(m.f)").unwrap();

      assert_eq!(scope.extract::<i64>(value).unwrap(), 3);

      assert_eq!(
        scope
          .evaluate(Context::Module("n"), "bar", "1")
          .unwrap_err()
          .to_string(),
        "module `n` was not found"
      );
    });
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

  #[cfg(feature = "jit")]
  #[cfg_attr(miri, ignore)]
  #[test]
  fn packages() {
    #[track_caller]
    fn case(package: Package, source: &str, expected: Result<&str, &str>) {
      let (entries, result) = record(source, |vm| vm.package(package));

      assert_eq!(
        result.as_ref().map(String::as_str).map_err(String::as_str),
        expected
          .map_err(|message| message.replace('~', "`"))
          .as_deref()
          .map_err(String::as_str)
      );

      assert_eq!(replay(&entries, None).0, result.map(|_| ()));
    }

    let package = || {
      Package::new(
        "foo",
        "(define (bar x) (baz [x])) (define bob 1) (export bar bob)",
      )
      .function("baz", |list: Vec<i64>| list.len())
    };

    case(package(), "(import foo) [(foo.bar 5) foo.bob]", Ok("[1 1]"));
    case(
      package(),
      "(import foo) foo.baz",
      Err("foo:1:14: ~foo~ does not export ~baz~"),
    );
    case(package(), "baz", Err("foo:1:1: ~baz~ is not defined"));
    case(
      package(),
      "(import foo) (foo.bar nil)",
      Err("foo.fy:1:17: expected integer, found nil"),
    );
    case(
      Package::new("fy/foo", "(define (bar x) (+ x 1)) (export bar)"),
      "(import fy/foo) (foo.bar nil)",
      Err("foo:1:17: expected number, found nil"),
    );
  }

  #[cfg_attr(miri, ignore)]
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

  #[cfg_attr(miri, ignore)]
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
    matches("(Foo 1)", "{a: b:} => [a b]", "[1 2]");
    matches("(Foo 1)", "{a: 2} => 1 {c:} => 2 {1: _} => 3", "0");
    matches("(Foo 1)", "{a: & _} => 1 {} => 2", "2");
    matches("Bar", "{a:} => 1 {& _} => 2 {} => 3", "3");
    matches("Foo", "{} => 1", "0");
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

  #[cfg_attr(miri, ignore)]
  #[test]
  fn poll() {
    let mut vm = Vm::new();

    vm.attach(Debugger(RefCell::new(
      |scope: &mut Scope, _: Option<(&Error, &[Call])>| {
        scope.run("bar", "(define (f) false)").unwrap();
        Restart::Abort
      },
    )));

    vm.fuel(Some(5000));

    vm.scope(|scope| {
      scope
        .run("foo", "(define (f) true) (while (f))")
        .map(|_| ())
        .unwrap();
    });

    vm.detach();

    assert!(vm.metered);
  }

  #[cfg_attr(miri, ignore)]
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

  #[cfg_attr(miri, ignore)]
  #[test]
  fn recordings_of_interrupts() {
    #[track_caller]
    fn case(polls: bool) {
      let read = |vm: &mut Vm| {
        vm.scope(|scope| {
          let n = scope.run("baz", "n").unwrap();

          scope.display(n)
        })
      };

      let interrupt = Interrupt::default();

      let entries = Rc::new(RefCell::new(Vec::new()));

      let mut vm = Vm::stress();

      vm.raw_function("stop", {
        let interrupt = interrupt.clone();

        move |scope, _| {
          interrupt.trigger();

          if polls {
            scope.poll()?;
          }

          scope.value(())
        }
      })
      .unwrap();

      vm.scope(|scope| {
        scope.interruptible(&interrupt, |scope| {
          scope
            .run("foo", "(define (f) nil) (f) (f) (f)")
            .map(|_| ())
            .unwrap();
        });
      });

      let recorded = entries.clone();

      vm.record(move |entry| {
        recorded.borrow_mut().push(entry);
        Ok(())
      })
      .unwrap();

      let result = vm.scope(|scope| {
        scope.interruptible(&interrupt, |scope| {
          scope
            .run(
              "foo",
              "(define n 0)
               (define (f)
                 (set! n (+ n 1))
                 (if (= n 700) (stop) nil)
                 (f))
               (f)",
            )
            .map(|_| ())
        })
      });

      assert_eq!(result.unwrap_err().to_string(), "interrupted");

      let expected = read(&mut vm);

      let mut vm = Vm::stress();

      vm.scope(|scope| scope.replay(entries.take(), None))
        .unwrap();

      assert_eq!(read(&mut vm), expected);
    }

    case(false);
    case(true);
  }

  #[cfg_attr(miri, ignore)]
  #[test]
  fn recordings() {
    let source = "(import m)
      (define (g x) (f x))
      (print (read-line) (read-line))
      (print (try (h) (catch e => e.message)))
      (print (g 1) (m.d))";

    let output = Output::default();

    let (entries, result) = record(source, |vm| {
      vm.output(output.clone());

      vm.input(io::Cursor::new("foo\r\n"));

      vm.loader(|_| Ok("(define (d) (f nil)) (export d)".into()));

      vm.raw_function("f", |scope, _| {
        let literal = Literal::List(vec![
          Literal::Map(vec![(
            Literal::String("a".into()),
            Literal::Float(f64::NAN),
          )]),
          Literal::Symbol(scope.vm.store.intern("b")),
          Literal::Boolean(true),
          Literal::Integer(i64::MAX),
          Literal::List(Vec::new()),
        ]);

        let value = scope.vm.store.literal(&literal);

        Ok(scope.push(value))
      })
      .unwrap();

      vm.function("h", || Err::<(), &str>("bar")).unwrap();
    });

    assert_eq!(result, Ok("nil".into()));

    let mut vm = Vm::stress();

    let replayed = Output::default();

    vm.output(replayed.clone());

    vm.scope(|scope| scope.replay(entries, None)).unwrap();

    let [output, replayed] = [output, replayed]
      .map(|output| String::from_utf8(output.0.take()).unwrap());

    assert_eq!(output.lines().count(), 3);
    assert_eq!(replayed, output);
  }

  #[cfg_attr(miri, ignore)]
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

  #[cfg_attr(miri, ignore)]
  #[test]
  fn reexpansion() {
    #[track_caller]
    fn case(sources: &[&str], expected: &str) {
      let mut vm = Vm::stress();

      vm.loader(|_| {
      Ok(
        "(macro (m a) [a]) (macro (n a) (m a)) (define (f) (m 1)) (export f m n)"
          .into(),
      )
    });

      let actual = vm.scope(|scope| {
        let (last, sources) = sources.split_last().unwrap();

        for source in sources {
          let (context, source) = match source.strip_prefix("m: ") {
            None => (Context::Main, *source),
            Some(source) => (Context::Module("m"), source),
          };

          scope.evaluate(context, "foo", source).unwrap();
        }

        match scope.run("bar", last) {
          Err(error) => error.to_string(),
          Ok(value) => scope.display(value),
        }
      });

      assert_eq!(actual, expected, "{sources:?}");
    }

    case(
      &["(macro (m) 1) (define (f) (m))", "(macro (m) 2)", "(f)"],
      "2",
    );
    case(
      &[
        "(macro (m) 1) (define (f) (m))",
        "(macro (m) 2)",
        "(macro (m) 3)",
        "(f)",
      ],
      "3",
    );
    case(
      &["(macro (m) 1) (define f (fn () (m)))", "(macro (m) 2) (f)"],
      "2",
    );
    case(
      &[
        "(macro (m) 1) (macro (n) (m)) (define (f) (n))",
        "(macro (m) 2)",
        "(f)",
      ],
      "2",
    );
    case(
      &[
        "(macro (m a) 1) (define (f) (m 5))",
        "(define (m a) a)",
        "(f)",
      ],
      "5",
    );
    case(&["(macro (m) 1) (define x (m))", "(macro (m) 2)", "x"], "1");
    case(
      &[
        "(macro (m) 1) (define (f) (m))",
        "(set! f 5)",
        "(macro (m) 2)",
        "f",
      ],
      "5",
    );
    case(
      &[
        "(macro (m) 1) (define (f) (m))",
        "(define (f) 5)",
        "(macro (m) 2)",
        "(f)",
      ],
      "5",
    );
    case(
      &["(macro (m) 1) (define (f) (m))", "(macro (m a) a)"],
      "foo:1:27: expected `(m a)`",
    );
    case(
      &[
        "(macro (m) 1) (define (f) (m))",
        "(macro (m a) a) (define (f) (m 2))",
        "(f)",
      ],
      "2",
    );
    case(
      &[
        "(import m) (define (g) [(m.f) (m.m 1) (m.n 2)])",
        "m: (macro (m a) [a a])",
        "(g)",
      ],
      "[[1 1] [1 1] [2 2]]",
    );
  }

  #[cfg_attr(miri, ignore)]
  #[test]
  fn retry() {
    #[track_caller]
    fn case(source: &str, fix: &'static str, index: usize, expected: &str) {
      assert_eq!(
        run(source, move |scope, _, _| {
          scope.run("bar", fix).unwrap();
          Restart::Retry(index)
        }),
        Ok(expected.into()),
        "{source}"
      );
    }

    case(
      "(define (f x) (+ x nil)) (define (g a) (+ 1 (f a))) (g 2)",
      "(define (f x) (* x 10))",
      0,
      "21",
    );
    case(
      "(define (f x) (+ x nil)) (define (g a) (+ 1 (f a))) (+ 1 (g 2))",
      "(define (g a) a)",
      1,
      "3",
    );
    case(
      "(define y nil) (define (f a & r b: c: 2) [a r b c (+ y 1)]) (f 1 [2] 3 b: 4)",
      "(set! y 5)",
      0,
      "[1 [[2] 3] 4 2 6]",
    );
    case(
      "(define y nil) (map [1 2] (fn (x) (+ x y)))",
      "(set! y 1)",
      0,
      "[2 3]",
    );
    case(
      "(define (f x y: 2) (set! x 3) (define (g) (set! y 4)) (g) (+ x nil)) (f 1)",
      "(define (f x y: 5) [x y])",
      0,
      "[1 5]",
    );
    case(
      "(struct A x) (define (f a) a.y) (f (A 1))",
      "(define f .x)",
      0,
      "1",
    );
  }

  #[cfg_attr(miri, ignore)]
  #[test]
  fn assignments_while_paused() {
    #[track_caller]
    fn case(source: &str, edit: &'static str, expected: &str) {
      let source = format!("(define (e) (+ 1 nil)) {source}");

      let actual = run(&source, move |scope, _, calls| {
        let result = scope
          .evaluate(Context::Call(&calls[1]), "bar", edit)
          .map(|_| ());

        let (call, value) = match result {
          Err(Error::Raised { .. }) | Ok(()) => (0, None),
          Err(error) => (1, Some(error.to_string())),
        };

        let value = scope.value(value).unwrap();

        Restart::Return(call, scope.root(value))
      });

      assert_eq!(actual, Ok(expected.into()), "{source}");
    }

    let plain = "(define (f b) (e) b) (f 1)";

    case(plain, "(set! b 5)", "5");
    case(plain, "(define (g) (set! b [5])) (g)", "[5]");
    case(plain, "(set! b 5) (+ 1 nil)", "5");
    case(
      "(define (f b) (define (g) (set! b (* b 2)) b) (e) (g)) (f 1)",
      "(set! b 5)",
      "10",
    );
    case(
      "(define (f b) (define (g) (e) b) (set! b 2) (g)) (f 1)",
      "(set! b 5)",
      "5",
    );
    case(
      "(define (f b) (define (g) (e) b) (g)) (f 1)",
      "(set! b 5)",
      "\"bar:1:7: `b` can't be assigned\"",
    );
  }

  #[cfg_attr(miri, ignore)]
  #[test]
  fn returns() {
    assert_eq!(
      run(
        "(define (f x) (+ x nil)) (define (g a) (+ 1 (f a))) (g 2)",
        |scope, _, calls| {
          let value = scope
            .evaluate(Context::Call(&calls[0]), "bar", "(+ x 5)")
            .unwrap();

          Restart::Return(0, scope.root(value))
        }
      ),
      Ok("8".into())
    );
  }

  #[cfg_attr(miri, ignore)]
  #[test]
  fn returns_from_other_vms_are_refused() {
    let mut errors = Vec::new();

    run("(define (f) (+ 1 nil)) (f)", move |_, error, _| {
      errors.push(error.to_string());

      if let [_, error] = errors.as_slice() {
        assert_eq!(error, "a value belongs to a different VM");
        return Restart::Abort;
      }

      Vm::new().scope(|scope| {
        let value = scope.value("foo").unwrap();

        Restart::Return(0, scope.root(value))
      })
    })
    .unwrap_err();
  }

  #[cfg_attr(miri, ignore)]
  #[test]
  fn stops() {
    #[track_caller]
    fn case(source: &str, expected: &[&str]) {
      let (entries, _) = record(source, |_| {});

      let (_, steps, _) = replay(&entries, None);

      let actual = (1..=steps)
        .flat_map(|step| {
          let (result, _, lines) = replay(&entries, Some(step));

          assert_eq!(result, Err("interrupted".into()));

          lines
        })
        .collect::<Vec<String>>();

      assert_eq!(actual, expected, "{source}");
    }

    case("(print 1)\n\n(print 2)", &["foo:1 ", "foo:3 "]);
    case(
      "(define (f x)\n(+ x 1))\n(f 1)\n(f 2)",
      &[
        "foo:1 ",
        "foo:3 ",
        "foo:2 x=1",
        "foo:3 ",
        "foo:4 ",
        "foo:2 x=2",
      ],
    );
    case(
      "(define (f x)\n(if (= x 0) 1 (f (- x 1))))\n(f 2)",
      &["foo:1 ", "foo:3 ", "foo:2 x=2", "foo:2 x=1", "foo:2 x=0"],
    );
    case(
      "(define (f x)\n(let (y 2)\n(+ y nil)))\n(f 1)",
      &["foo:1 ", "foo:4 ", "foo:2 x=1", "foo:3 x=1 y=2"],
    );
  }

  #[cfg_attr(miri, ignore)]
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
      "foo:1:1: number is out of range",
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

  #[cfg_attr(miri, ignore)]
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
    error(
      "(struct Foo) Foo.bar",
      "foo:1:14: ~Foo~ has no field or method ~bar~",
    );
    error("(struct Foo a) (Foo)", "foo:1:16: missing ~a:~");
  }

  #[cfg_attr(miri, ignore)]
  #[test]
  fn unpaused() {
    #[track_caller]
    fn case(source: &str) {
      run(source, |_, _, _| panic!("paused")).ok();
    }

    case("(+ 1 nil)");
    case("(define (f) (+ 1 nil)) (try (f) (catch _ => 1))");
    case("(define (f) (f) 1) (f)");
    case("(define (f) foo)");
  }

  #[cfg_attr(miri, ignore)]
  #[test]
  fn unrecordable() {
    #[track_caller]
    fn case(
      f: impl for<'scope, 'env> Fn(
        &mut Scope<'scope, 'env>,
        &[Handle<'scope>],
      ) -> Result<Handle<'scope>>
      + 'static,
      expected: &str,
    ) {
      let (_, result) = record("(f)", |vm| vm.raw_function("f", f).unwrap());

      assert_eq!(result, Err(expected.into()));
    }

    case(
      |scope, _| scope.global("print"),
      "a function can't be recorded",
    );
    case(
      |scope, _| scope.run("bar", "1"),
      "a host function that runs code can't be recorded",
    );
    case(
      |scope, _| {
        let value = scope.value(Vec::<i64>::new())?;
        (0..24).try_fold(value, |value, _| scope.cons(value, value))
      },
      "very large data can't be recorded",
    );
    case(
      |scope, _| {
        let empty = scope.value(Vec::<i64>::new())?;
        (0..32).try_fold(empty, |value, _| scope.cons(value, empty))
      },
      "deeply nested data can't be recorded",
    );
  }

  #[cfg_attr(miri, ignore)]
  #[test]
  fn variables() {
    #[track_caller]
    fn case(source: &str, expected: &'static [(&'static str, &'static str)]) {
      run(source, move |scope, _, calls| {
        assert_eq!(
          calls[0]
            .variables
            .iter()
            .map(|Variable { name, value, .. }| (name.as_str(), value.as_str()))
            .collect::<Vec<(&str, &str)>>(),
          expected
        );

        for Variable { name, value, .. } in &calls[0].variables {
          let actual = scope
            .evaluate(Context::Call(&calls[0]), "bar", name)
            .unwrap();

          assert_eq!(scope.display(actual), *value);
        }

        Restart::Abort
      })
      .unwrap_err();
    }

    case(
      "(define (f a b: 2) (let (c \"d\") (+ a nil))) (f 1)",
      &[("a", "1"), ("b", "2"), ("c", "\"d\"")],
    );
    case(
      "(define (f a) (let (b 1) b) (let (a 2 c 3) (+ a nil))) (f 1)",
      &[("a", "2"), ("c", "3")],
    );
    case(
      "(define (f a) (define b 1) (set! b 2) (define (g c) (+ b a c nil)) (g 3)) (f 1)",
      &[("a", "1"), ("b", "2"), ("c", "3")],
    );
    case(
      "(define (f [a & b]) (match b [c d] => (+ c nil))) (f [1 2 3])",
      &[("a", "1"), ("b", "[2 3]"), ("c", "2"), ("d", "3")],
    );
    case("(define (f a) (define b (+ a nil)) b) (f 1)", &[("a", "1")]);
    case(
      "(define (f) (for (a [1 2]) (when (= a 2) (+ a nil)))) (f)",
      &[("a", "2")],
    );
  }
}
