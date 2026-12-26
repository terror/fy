use {
  fy_syntax::{Key, Span},
  snafu::{OptionExt, Snafu, ensure},
  std::{
    collections::{BTreeMap, BTreeSet},
    marker::PhantomData,
    ops,
    rc::Rc,
    slice,
    sync::Arc,
  },
  verifier_state::VerifierState,
};

#[macro_use]
mod macros;

pub use {
  argument::Argument,
  call_shape::CallShape,
  capture::Capture,
  frame::Frame,
  id::Id,
  ids::{
    Address, CallId, CaptureId, ConstantId, EntriesId, FieldId, GlobalId,
    NameId, PrototypeId, Slot, StructureId,
  },
  instruction::Instruction,
  intrinsic::Intrinsic,
  literal::Literal,
  local::Local,
  map_entry::MapEntry,
  operand::Operand,
  operator::Operator,
  origin::Origin,
  prototype::Prototype,
  script::Script,
  short::Short,
  structure::Structure,
  table::Table,
  target::Target,
  verifier::Verifier,
  verify_error::VerifyError,
};

mod argument;
mod call_shape;
mod capture;
mod frame;
mod id;
mod ids;
mod instruction;
mod intrinsic;
mod literal;
mod local;
mod map_entry;
mod operand;
mod operator;
mod origin;
mod prototype;
mod script;
mod short;
mod structure;
mod table;
mod target;
mod verifier;
mod verifier_state;
mod verify_error;
