use {
  binder::Binder,
  class::Class,
  class_id::ClassId,
  collection::Collection,
  count::Count,
  digest::Digest,
  function_id::FunctionId,
  fy_bytecode::{
    Address, Argument, CallShape, Capture, CaptureId, ConstantId, Frame,
    GlobalId, Id, Instruction, Intrinsic, Literal, Local, MapEntry, NameId,
    Operand, Operator, Origin, Prototype, PrototypeId, Script, Structure,
    StructureId, Table, Target, id,
  },
  fy_compiler::{
    Binding, Definition, Environment, Failure, Namespace, Outer, Program,
    Transformer,
  },
  fy_syntax::{DatumKind, Key, Mark, Module},
  guard::Guard,
  handler::Handler,
  header::Header,
  heap::Heap,
  indexmap::IndexSet,
  inputs::Inputs,
  inspector::Inspector,
  library::Library,
  loan::Loan,
  location::Location,
  member::Member,
  meter::Meter,
  module_state::ModuleState,
  modules::Modules,
  native::Native,
  number::Number,
  object::Object,
  piece::Piece,
  place::Place,
  prelude::Prelude,
  printer::Printer,
  progress::Progress,
  projection::Projection,
  recorder::Recorder,
  resumption::Resumption,
  seed::Seed,
  snafu::{Backtrace, IntoError, OptionExt, ResultExt, Snafu, ensure},
  std::{
    any::{Any, TypeId, type_name},
    borrow::Cow,
    cell::Cell,
    cmp::{self, Ordering},
    collections::{BTreeMap, BTreeSet, VecDeque},
    fmt::{self, Display, Formatter},
    hash::{BuildHasher, DefaultHasher, Hasher, RandomState},
    io::{self, BufRead, Write},
    iter,
    marker::PhantomData,
    mem,
    rc::{Rc, Weak},
    slice,
    str::FromStr,
    sync::{
      Arc, LazyLock,
      atomic::{self, AtomicBool, AtomicU64},
    },
  },
  store::Store,
  survivors::Survivors,
  suspension::Suspension,
  tape::Tape,
  tracer::Tracer,
  unpacked::Unpacked,
  value::Value,
};

#[cfg(feature = "jit")]
use {
  bridge::Bridge,
  fy_bytecode::Verifier,
  fy_jit::{Exit, Host, Jit, Layout, Memory, Registers},
  tier::Tier,
};

#[cfg(test)]
use std::panic::{self, AssertUnwindSafe};

pub use fy_syntax::{Diagnostic, Note, Span};

pub use {
  call::Call, config::Config, context::Context, entry::Entry, error::Error,
  from_value::FromValue, function::Function, functions::arguments,
  handle::Handle, host_type::HostType, interrupt::Interrupt,
  into_value::IntoValue, kind::Kind, method::Method, monitor::Monitor,
  package::Package, plain::Plain, present::Present, restart::Restart,
  root::Root, scope::Scope, shape::Shape, variable::Variable, vm::Vm,
};

type Loader = Rc<dyn Fn(&str) -> Result<String>>;

pub type Result<T = (), E = Error> = std::result::Result<T, E>;

mod binder;
#[cfg(feature = "jit")]
mod bridge;
mod call;
mod class;
mod class_id;
mod collection;
mod config;
mod context;
mod count;
mod digest;
mod entry;
mod environment;
mod error;
mod from_value;
mod function;
mod function_id;
mod functions;
mod guard;
mod handle;
mod handler;
mod header;
mod heap;
mod host_type;
mod inputs;
mod inspector;
mod interrupt;
mod into_value;
mod kind;
mod library;
mod loan;
mod location;
mod member;
mod meter;
mod method;
mod module_state;
mod modules;
mod monitor;
mod native;
mod number;
mod object;
mod package;
mod piece;
mod place;
mod plain;
mod prelude;
mod present;
mod printer;
mod progress;
mod projection;
mod recorder;
mod restart;
mod resumption;
mod root;
mod scope;
mod seed;
mod shape;
mod store;
mod survivors;
mod suspension;
mod tape;
#[cfg(feature = "jit")]
mod tier;
mod tracer;
mod unpacked;
mod value;
mod variable;
mod vm;
