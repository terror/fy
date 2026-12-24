#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum CoreForm {
  And,
  Begin,
  Cond,
  Define,
  DefineOnce,
  Export,
  Fn,
  For,
  If,
  Import,
  Let,
  Macro,
  Match,
  Or,
  Quote,
  Set,
  Struct,
  Thread,
  Try,
  Unless,
  Update,
  When,
  While,
  With,
}

impl CoreForm {
  pub(crate) const ALL: &[Self] = &[
    Self::And,
    Self::Begin,
    Self::Cond,
    Self::Define,
    Self::DefineOnce,
    Self::Export,
    Self::Fn,
    Self::For,
    Self::If,
    Self::Import,
    Self::Let,
    Self::Macro,
    Self::Match,
    Self::Or,
    Self::Quote,
    Self::Set,
    Self::Struct,
    Self::Thread,
    Self::Try,
    Self::Unless,
    Self::Update,
    Self::When,
    Self::While,
    Self::With,
  ];

  pub(crate) fn from_name(name: &str) -> Option<Self> {
    Self::ALL.iter().copied().find(|form| form.name() == name)
  }

  pub(crate) fn name(self) -> &'static str {
    match self {
      Self::And => "and",
      Self::Begin => "begin",
      Self::Cond => "cond",
      Self::Define => "define",
      Self::DefineOnce => "define-once",
      Self::Export => "export",
      Self::Fn => "fn",
      Self::For => "for",
      Self::If => "if",
      Self::Import => "import",
      Self::Let => "let",
      Self::Macro => "macro",
      Self::Match => "match",
      Self::Or => "or",
      Self::Quote => "quote",
      Self::Set => "set!",
      Self::Struct => "struct",
      Self::Thread => "->",
      Self::Try => "try",
      Self::Unless => "unless",
      Self::Update => "update!",
      Self::When => "when",
      Self::While => "while",
      Self::With => "with",
    }
  }

  pub(crate) fn usage(self) -> &'static str {
    match self {
      Self::And => "(and value ...)",
      Self::Begin => "(begin body ...)",
      Self::Cond => "(cond test => result ... else => result)",
      Self::Define => {
        "(define name value)` or `(define (name parameter ...) body ...)"
      }
      Self::DefineOnce => "(define-once name value)",
      Self::Export => "(export name ...)",
      Self::Fn => "(fn (parameter ...) body ...)",
      Self::For => "(for (name list ...) body ...)",
      Self::If => "(if test then else)",
      Self::Import => "(import path/name as: name only: [name ...])",
      Self::Let => "(let (name value ...) body ...)",
      Self::Macro => "(macro (name pattern ...) body ...)",
      Self::Match => "(match value pattern => result ...)",
      Self::Or => "(or value ...)",
      Self::Quote => "(quote value)",
      Self::Set => "(set! name value)",
      Self::Struct => "(struct Name field ...)",
      Self::Thread => "(-> value step ...)",
      Self::Try => {
        "(try body ... (catch pattern => result ...) (finally body ...))"
      }
      Self::Unless => "(unless test body ...)",
      Self::Update => "(update! name function argument ...)",
      Self::When => "(when test body ...)",
      Self::While => "(while test body ...)",
      Self::With => "(with value field: value ...)",
    }
  }
}
