use super::*;

type Enter = extern "C" fn(*mut Context, *mut u64, usize, *const u8) -> u64;

pub struct Jit {
  builder: FunctionBuilderContext,
  enter: Enter,
  entries: Vec<Entry>,
  full: bool,
  layout: Layout,
  leaf: *const u8,
  module: Option<JITModule>,
  resumes: Vec<Vec<bool>>,
}

impl Jit {
  pub const CAPACITY: usize = 1 << 26;
  pub(crate) const FAILED: u64 = u64::MAX;
  pub(crate) const FINISHED: u64 = 1;
  const MAX_COST: usize = 1 << 9;
  pub(crate) const STEP: u64 = 0;

  pub fn compile<T: Pod>(
    &mut self,
    id: PrototypeId,
    prototype: &Prototype,
    heights: &BTreeMap<Address, usize>,
    constants: &[T],
  ) {
    let source = Source {
      constants: bytemuck::cast_slice(constants),
      heights,
      id,
      prototype,
    };

    match self.define(source) {
      Err(ModuleError::Compilation(_)) => {}
      Err(_) => self.full = true,
      Ok((entry, resumes)) => {
        if self.entries.len() <= id.index() {
          self.entries.resize(id.index() + 1, Entry::EMPTY);
          self.resumes.resize(id.index() + 1, Vec::new());
        }

        self.entries[id.index()] = entry;

        self.resumes[id.index()] = prototype
          .code
          .entries()
          .map(|(address, _)| resumes.contains(&address))
          .collect();
      }
    }
  }

  fn cost(prototype: &Prototype) -> usize {
    prototype
      .code
      .iter()
      .map(|instruction| match instruction {
        Instruction::Binary { .. } | Instruction::JumpUnlessBinary { .. } => 2,
        _ => 1,
      })
      .sum()
  }

  fn define(
    &mut self,
    source: Source,
  ) -> ModuleResult<(Entry, BTreeSet<Address>)> {
    let prototype = source.prototype;

    let module = self.module.as_mut().unwrap();

    let mut context = module.make_context();

    context.func.signature = Self::signature(module);

    let function =
      module.declare_anonymous_function(&context.func.signature)?;

    context.func.name = UserFuncName::user(0, function.as_u32());

    let builder = FunctionBuilder::new(&mut context.func, &mut self.builder);

    let signature = Self::signature(module);

    let leaf = Self::leaf_signature(module);

    let compiler =
      Compiler::new(builder, source, self.layout, self.leaf, signature, leaf);

    let (resumes, size) = compiler.compile(module.target_config());

    module.define_function(function, &mut context)?;

    module.finalize_definitions()?;

    let simple = !prototype.rest && prototype.labels.is_empty();

    let entry = Entry {
      code: module.get_finalized_function(function),
      parameters: if simple {
        prototype.positional
      } else {
        usize::MAX
      },
      size,
    };

    Ok((entry, resumes))
  }

  pub(crate) fn heap<T>(registers: &Registers<T>) -> usize {
    let base = usize::try_from(registers.base).unwrap();

    (registers.heap.as_ptr() as usize)
      .wrapping_sub(base.wrapping_mul(size_of::<u64>()))
  }

  pub fn is_accepted(&self, prototype: &Prototype) -> bool {
    !self.full && Self::cost(prototype) <= Self::MAX_COST
  }

  pub fn is_compiled(&self, prototype: PrototypeId) -> bool {
    self
      .entries
      .get(prototype.index())
      .is_some_and(|entry| !entry.code.is_null())
  }

  pub fn is_entry(&self, frame: &Frame) -> bool {
    self
      .resumes
      .get(frame.prototype.index())
      .and_then(|resumes| resumes.get(frame.position.index()))
      .is_some_and(|resume| *resume)
  }

  pub fn is_full(&self) -> bool {
    self.full
  }

  fn leaf_signature(module: &JITModule) -> Signature {
    let mut signature = module.make_signature();

    signature.params.extend([AbiParam::new(I64); 7]);
    signature.returns.push(AbiParam::new(I64));

    signature
  }

  #[expect(unsafe_code)]
  pub fn new<H: Host>(layout: Layout, capacity: usize) -> Option<Self> {
    assert_eq!(size_of::<H::Value>(), size_of::<u64>());

    let mut flags = settings::builder();

    flags.set("enable_verifier", "false").unwrap();
    flags.set("is_pic", "false").unwrap();
    flags.set("preserve_frame_pointers", "true").unwrap();
    flags.set("use_colocated_libcalls", "false").unwrap();

    let isa = cranelift_native::builder()
      .ok()?
      .finish(Flags::new(flags))
      .ok()?;

    let mut jit = JITBuilder::with_isa(isa, default_libcall_names());

    jit.memory_provider(Box::new(LimitedMemory::new(capacity)));

    let mut module = JITModule::new(jit);

    let mut builder = FunctionBuilderContext::new();

    let mut context = module.make_context();

    context
      .func
      .signature
      .params
      .extend([AbiParam::new(I64); 4]);

    context.func.signature.returns.push(AbiParam::new(I64));

    let function = module
      .declare_anonymous_function(&context.func.signature)
      .ok()?;

    let mut body = FunctionBuilder::new(&mut context.func, &mut builder);

    let block = body.create_block();

    body.append_block_params_for_function_params(block);
    body.switch_to_block(block);

    let parameters = body.block_params(block).to_vec();

    let signature = body.import_signature(Self::signature(&module));

    let call =
      body
        .ins()
        .call_indirect(signature, parameters[3], &parameters[..3]);

    let status = body.inst_results(call)[0];

    body.ins().return_(&[status]);
    body.seal_all_blocks();
    body.finalize(module.target_config());

    module.define_function(function, &mut context).ok()?;

    module.finalize_definitions().ok()?;

    let enter = unsafe {
      mem::transmute::<*const u8, Enter>(
        module.get_finalized_function(function),
      )
    };

    Some(Self {
      builder,
      enter,
      entries: Vec::new(),
      full: false,
      layout,
      leaf: leaf::<H> as *const u8,
      module: Some(module),
      resumes: Vec::new(),
    })
  }

  #[expect(unsafe_code)]
  pub fn run<H: Host>(&self, host: &mut H, frame: Frame, floor: usize) -> Exit {
    assert!(self.is_entry(&frame));

    let Entry { code, size, .. } = self.entries[frame.prototype.index()];

    let registers = host.registers();

    let heap = Self::heap(&registers);

    let Registers {
      constants,
      frames,
      frames_limit,
      globals,
      roots,
      roots_limit,
      ..
    } = registers;

    let needed = frame.base + size;

    roots.reserve(needed.saturating_sub(roots.len()));

    let mut context = Context {
      base: 0,
      constants: constants.as_ptr().cast(),
      entries: self.entries.as_ptr(),
      entries_length: self.entries.len(),
      floor,
      frames: frames.as_mut_ptr(),
      frames_length: frames.len(),
      frames_limit: frames_limit.min(frames.capacity()),
      globals: globals.as_mut_ptr().cast(),
      heap,
      host: ptr::null_mut(),
      panic: None,
      position: 0,
      prototype: 0,
      roots: roots.as_mut_ptr().cast(),
      roots_length: 0,
      roots_limit: roots_limit.min(roots.capacity()),
    };

    context.host = ptr::from_mut(host).cast();

    let base = unsafe { context.roots.add(frame.base) };

    let status =
      (self.enter)(&raw mut context, base, frame.position.index(), code);

    let Registers { frames, roots, .. } = host.registers();

    unsafe {
      frames.set_len(context.frames_length);
      roots.set_len(context.roots_length);
    }

    if let Some(payload) = context.panic {
      panic::resume_unwind(payload);
    }

    if status == Self::FINISHED {
      Exit::Finished
    } else {
      Exit::Step(Frame {
        base: context.base,
        position: Address::new(context.position),
        prototype: PrototypeId::new(context.prototype),
      })
    }
  }

  fn signature(module: &JITModule) -> Signature {
    let mut signature = module.make_signature();

    signature.call_conv = CallConv::Tail;
    signature.params.extend([AbiParam::new(I64); 3]);
    signature.returns.push(AbiParam::new(I64));

    signature
  }
}

impl Drop for Jit {
  #[expect(unsafe_code)]
  fn drop(&mut self) {
    if let Some(module) = self.module.take() {
      unsafe {
        module.free_memory();
      }
    }
  }
}
