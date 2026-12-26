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
  fy_bytecode::{
    Address, Argument, CallId, CallShape, Capture, CaptureId, ConstantId,
    EntriesId, FieldId, GlobalId, Id, Instruction, Intrinsic, Literal, Local,
    MapEntry, NameId, Operand, Operator, Origin, Prototype, PrototypeId,
    Script, Short, Slot, Structure, StructureId, Table, Target, Verifier, id,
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
  snafu::Snafu,
  statement::Statement,
  std::{
    borrow::Cow,
    cell::{Cell, OnceCell},
    collections::{BTreeMap, BTreeSet},
    fmt::{self, Display, Formatter},
    iter, mem,
    rc::Rc,
    slice,
  },
  template_checker::TemplateChecker,
  term::Term,
  transcriber::Transcriber,
  unfolder::Unfolder,
  variable::Variable,
};

#[cfg(test)]
use test_environment::TestEnvironment;

type Names = Vec<(Name, Span)>;

type Result<T = (), E = CompileError> = std::result::Result<T, E>;

pub use {
  analysis::Analysis,
  binding::Binding,
  compile_error::CompileError,
  compile_error_kind::CompileErrorKind,
  definition::Definition,
  environment::Environment,
  expansion::Expansion,
  failure::Failure,
  functions::{analyze, compile, forms, lints, usage},
  index::Index,
  namespace::Namespace,
  occurrence::Occurrence,
  program::Program,
  referent::Referent,
  suggestion::Suggestion,
  symbol::Symbol,
  symbol_id::SymbolId,
  symbol_kind::SymbolKind,
  transformer::Transformer,
  warning::Warning,
};

mod analysis;
mod analyzer;
mod binding;
mod body_lowerer;
mod call_lowerer;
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
mod functions;
mod generator;
mod index;
mod jump;
mod label_parameter;
mod lambda;
mod level;
mod lint;
mod lint_context;
mod lowerer;
mod module_lowerer;
mod named_loop;
mod namespace;
mod occurrence;
mod pattern;
mod pattern_lowerer;
mod placement;
mod position;
mod program;
mod quoter;
mod reference;
mod referent;
mod reporter;
mod resolver;
mod rule;
mod scopes;
mod statement;
mod suggestion;
mod symbol;
mod symbol_id;
mod symbol_kind;
mod template_checker;
mod term;
#[cfg(test)]
mod test_environment;
mod transcriber;
mod transformer;
mod unfolder;
mod variable;
mod warning;
