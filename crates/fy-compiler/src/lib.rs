use {
  analyzer::Analyzer,
  connective::Connective,
  core_form::CoreForm,
  count::Count,
  expression::Expression,
  expression_kind::ExpressionKind,
  fy_syntax::{Datum, DatumKind, Key, Module, Prefix, Segment, Span},
  generator::Generator,
  jump::Jump,
  label_parameter::LabelParameter,
  lambda::Lambda,
  named_loop::NamedLoop,
  pattern::Pattern,
  position::Position,
  reference::Reference,
  snafu::{OptionExt, Snafu, ensure},
  std::{
    cell::{Cell, OnceCell},
    collections::{BTreeMap, BTreeSet},
    fmt::{self, Display, Formatter},
    iter,
    marker::PhantomData,
    mem, ops,
    rc::Rc,
    slice,
  },
  variable::Variable,
  verifier::Verifier,
  verifier_state::VerifierState,
  verify_error::VerifyError,
};

#[cfg(test)]
use test_environment::TestEnvironment;

#[macro_use]
mod macros;

pub use {
  analysis::Analysis,
  argument::Argument,
  binding::Binding,
  call_shape::CallShape,
  capture::Capture,
  compile_error::CompileError,
  compile_error_kind::CompileErrorKind,
  environment::Environment,
  failure::Failure,
  functions::{analyze, compile, forms, usage},
  id::Id,
  ids::{
    Address, CallId, CaptureId, ConstantId, EntriesId, FieldId, GlobalId,
    NameId, PrototypeId, Slot, StructureId, SymbolId,
  },
  index::Index,
  instruction::Instruction,
  intrinsic::Intrinsic,
  literal::Literal,
  map_entry::MapEntry,
  namespace::Namespace,
  occurrence::Occurrence,
  operand::Operand,
  operator::Operator,
  program::Program,
  prototype::Prototype,
  referent::Referent,
  script::Script,
  short::Short,
  structure::Structure,
  symbol::Symbol,
  symbol_kind::SymbolKind,
  table::Table,
  target::Target,
};

mod analysis;
mod analyzer;
mod argument;
mod binding;
mod call_shape;
mod capture;
mod compile_error;
mod compile_error_kind;
mod connective;
mod core_form;
mod count;
mod environment;
mod expression;
mod expression_kind;
mod failure;
mod functions;
mod generator;
mod id;
mod ids;
mod index;
mod instruction;
mod intrinsic;
mod jump;
mod label_parameter;
mod lambda;
mod literal;
mod map_entry;
mod named_loop;
mod namespace;
mod occurrence;
mod operand;
mod operator;
mod pattern;
mod position;
mod program;
mod prototype;
mod reference;
mod referent;
mod script;
mod short;
mod structure;
mod symbol;
mod symbol_kind;
mod table;
mod target;
#[cfg(test)]
mod test_environment;
mod variable;
mod verifier;
mod verifier_state;
mod verify_error;
