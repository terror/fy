use super::*;

macro_rules! core_forms {
  ($($variant:ident => $form:ident,)*) => {
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub(crate) enum CoreForm {
      $($variant,)*
    }

    impl CoreForm {
      pub(crate) const ALL: &[Self] = &[
        $(Self::$variant,)*
      ];

      pub(crate) fn analyze<E: Environment>(
        self,
        analyzer: &mut Analyzer<'_, E>,
        items: &[Datum],
        span: Span,
      ) -> Result<ExpressionKind> {
        match self {
          $(Self::$variant => <$form as Form>::analyze(analyzer, items, span),)*
        }
      }

      pub(crate) fn declare<E: Environment>(
        self,
        analyzer: &mut Analyzer<'_, E>,
        items: &[Datum],
        span: Span,
        declared: &mut BTreeSet<Name>,
      ) -> Result {
        match self {
          $(Self::$variant => <$form as Form>::declare(analyzer, items, span, declared),)*
        }
      }

      pub(crate) fn from_name(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|form| form.name() == name)
      }

      pub(crate) fn name(self) -> &'static str {
        match self {
          $(Self::$variant => <$form as Form>::NAME,)*
        }
      }

      pub(crate) fn placement(self) -> Placement {
        match self {
          $(Self::$variant => <$form as Form>::PLACEMENT,)*
        }
      }

      pub(crate) fn prepare<E: Environment>(
        self,
        analyzer: &mut Analyzer<'_, E>,
        items: &[Datum],
        span: Span,
        declared: &mut BTreeSet<Name>,
      ) -> Result {
        match self {
          $(Self::$variant => <$form as Form>::prepare(analyzer, items, span, declared),)*
        }
      }

      pub(crate) fn usage(self) -> &'static str {
        match self {
          $(Self::$variant => <$form as Form>::USAGE,)*
        }
      }
    }
  };
}

core_forms! {
  And => AndForm,
  Begin => BeginForm,
  Cond => CondForm,
  Define => DefineForm,
  DefineOnce => DefineOnceForm,
  Export => ExportForm,
  Fn => FnForm,
  For => ForForm,
  If => IfForm,
  Import => ImportForm,
  Let => LetForm,
  Macro => MacroForm,
  Match => MatchForm,
  Or => OrForm,
  Quote => QuoteForm,
  Set => SetForm,
  Struct => StructForm,
  Thread => ThreadForm,
  Try => TryForm,
  Unless => UnlessForm,
  Update => UpdateForm,
  When => WhenForm,
  While => WhileForm,
  With => WithForm,
}
