use {
  analyzer::Analyzer,
  body_lowerer::BodyLowerer,
  call_lowerer::CallLowerer,
  connective::Connective,
  core_form::CoreForm,
  count::Count,
  expander::Expander,
  expression::Expression,
  expression_kind::ExpressionKind,
  form::{
    AndForm, BeginForm, CondForm, DefineForm, DefineOnceForm, ExportForm,
    FnForm, ForForm, Form, IfForm, ImportForm, LetForm, MacroForm, MatchForm,
    OrForm, QuoteForm, SetForm, StructForm, ThreadForm, TryForm, UnlessForm,
    UpdateForm, WhenForm, WhileForm, WithForm,
  },
  fragment::{Fragment, Fragments},
  functions::{
    claim, distinct_keys, grow, is_capitalized, is_function, pattern_names,
    target_names,
  },
  fy_syntax::{
    Datum, DatumKind, Key, Mark, Module, Name, Note, Prefix, Segment, Span,
  },
  generator::Generator,
  jump::Jump,
  label_parameter::LabelParameter,
  lambda::Lambda,
  level::Level,
  lint::{HiddenBuiltin, Lint, UnreachableCode, UnusedImport, UnusedVariable},
  lint_context::LintContext,
  lowerer::Lowerer,
  module_lowerer::ModuleLowerer,
  named_loop::NamedLoop,
  pattern::Pattern,
  pattern_lowerer::PatternLowerer,
  placement::Placement,
  position::Position,
  quoter::Quoter,
  reference::Reference,
  reporter::Reporter,
  resolver::Resolver,
  rule::Rule,
  scopes::Scopes,
  snafu::{OptionExt, Snafu, ensure},
  statement::Statement,
  std::{
    borrow::Cow,
    cell::{Cell, OnceCell},
    collections::{BTreeMap, BTreeSet},
    fmt::{self, Display, Formatter},
    iter,
    marker::PhantomData,
    mem, ops,
    rc::Rc,
    slice,
    sync::Arc,
  },
  template_checker::TemplateChecker,
  term::Term,
  transcriber::Transcriber,
  unfolder::Unfolder,
  variable::Variable,
  verifier::Verifier,
  verifier_state::VerifierState,
};

#[cfg(test)]
use test_environment::TestEnvironment;

type Names = Vec<(Name, Span)>;

type Result<T = (), E = CompileError> = std::result::Result<T, E>;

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
  definition::Definition,
  environment::Environment,
  expansion::Expansion,
  failure::Failure,
  frame::Frame,
  functions::{analyze, compile, forms, heights, lints, usage},
  id::Id,
  ids::{
    Address, CallId, CaptureId, ConstantId, EntriesId, FieldId, GlobalId,
    NameId, PrototypeId, Slot, StructureId, SymbolId,
  },
  index::Index,
  instruction::Instruction,
  intrinsic::Intrinsic,
  literal::Literal,
  local::Local,
  map_entry::MapEntry,
  namespace::Namespace,
  occurrence::Occurrence,
  operand::Operand,
  operator::Operator,
  origin::Origin,
  program::Program,
  prototype::Prototype,
  referent::Referent,
  script::Script,
  short::Short,
  structure::Structure,
  suggestion::Suggestion,
  symbol::Symbol,
  symbol_kind::SymbolKind,
  table::Table,
  target::Target,
  transformer::Transformer,
  verify_error::VerifyError,
  warning::Warning,
};

mod analysis;
mod analyzer;
mod argument;
mod binding;
mod body_lowerer;
mod call_lowerer;
mod call_shape;
mod capture;
mod compile_error;
mod compile_error_kind;
mod connective;
mod core_form;
mod count;
mod definition;
mod environment;
mod expander;
mod expansion;
mod expression;
mod expression_kind;
mod failure;
mod form;
mod fragment;
mod frame;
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
mod level;
mod lint;
mod lint_context;
mod literal;
mod local;
mod lowerer;
mod map_entry;
mod module_lowerer;
mod named_loop;
mod namespace;
mod occurrence;
mod operand;
mod operator;
mod origin;
mod pattern;
mod pattern_lowerer;
mod placement;
mod position;
mod program;
mod prototype;
mod quoter;
mod reference;
mod referent;
mod reporter;
mod resolver;
mod rule;
mod scopes;
mod script;
mod short;
mod statement;
mod structure;
mod suggestion;
mod symbol;
mod symbol_kind;
mod table;
mod target;
mod template_checker;
mod term;
#[cfg(test)]
mod test_environment;
mod transcriber;
mod transformer;
mod unfolder;
mod variable;
mod verifier;
mod verifier_state;
mod verify_error;
mod warning;
