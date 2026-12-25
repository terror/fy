use super::*;

mod and_form;
mod begin_form;
mod cond_form;
mod define_form;
mod define_once_form;
mod export_form;
mod fn_form;
mod for_form;
mod if_form;
mod import_form;
mod let_form;
mod macro_form;
mod match_form;
mod or_form;
mod quote_form;
mod set_form;
mod struct_form;
mod thread_form;
mod try_form;
mod unless_form;
mod update_form;
mod when_form;
mod while_form;
mod with_form;

pub(crate) use {
  and_form::AndForm, begin_form::BeginForm, cond_form::CondForm,
  define_form::DefineForm, define_once_form::DefineOnceForm,
  export_form::ExportForm, fn_form::FnForm, for_form::ForForm, if_form::IfForm,
  import_form::ImportForm, let_form::LetForm, macro_form::MacroForm,
  match_form::MatchForm, or_form::OrForm, quote_form::QuoteForm,
  set_form::SetForm, struct_form::StructForm, thread_form::ThreadForm,
  try_form::TryForm, unless_form::UnlessForm, update_form::UpdateForm,
  when_form::WhenForm, while_form::WhileForm, with_form::WithForm,
};

pub(crate) trait Form {
  const NAME: &'static str;
  const PLACEMENT: Placement = Placement::Anywhere;
  const USAGE: &'static str;

  fn analyze<E: Environment>(
    analyzer: &mut Analyzer<'_, E>,
    items: &[Datum],
    span: Span,
  ) -> Result<ExpressionKind>;

  fn declare<E: Environment>(
    _analyzer: &mut Analyzer<'_, E>,
    _items: &[Datum],
    _span: Span,
    _declared: &mut BTreeSet<Name>,
  ) -> Result {
    Ok(())
  }

  fn malformed<T>(span: Span) -> Result<T> {
    Err(CompileError::new(
      CompileErrorKind::Malformed { usage: Self::USAGE },
      span,
    ))
  }

  fn prepare<E: Environment>(
    _analyzer: &mut Analyzer<'_, E>,
    _items: &[Datum],
    _span: Span,
    _declared: &mut BTreeSet<Name>,
  ) -> Result {
    Ok(())
  }
}
