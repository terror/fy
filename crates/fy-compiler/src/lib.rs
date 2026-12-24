use {
  analyzer::Analyzer,
  core_form::CoreForm,
  count::Count,
  expression::Expression,
  expression_kind::ExpressionKind,
  fy_syntax::{Datum, DatumKind, Key, Module, Prefix, Segment, Span},
  generator::Generator,
  label_parameter::LabelParameter,
  lambda::Lambda,
  named_loop::NamedLoop,
  pattern::Pattern,
  reference::Reference,
  snafu::Snafu,
  std::{
    cell::{Cell, OnceCell},
    collections::{BTreeMap, BTreeSet},
    fmt::{self, Display, Formatter},
    iter, mem,
    rc::Rc,
    slice,
  },
  variable::Variable,
};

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
  structure::Structure,
  symbol::Symbol,
  symbol_kind::SymbolKind,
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
mod core_form;
mod count;
mod environment;
mod expression;
mod expression_kind;
mod failure;
mod functions;
mod generator;
mod index;
mod instruction;
mod intrinsic;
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
mod program;
mod prototype;
mod reference;
mod referent;
mod script;
mod structure;
mod symbol;
mod symbol_kind;
mod target;
mod variable;
