use super::*;

pub(crate) struct Prelude;

impl Prelude {
  const NAME: &str = "prelude.fy";
  const TEXT: &str = include_str!("prelude.fy");

  pub(crate) fn module() -> &'static Module {
    static MODULE: LazyLock<Module> =
      LazyLock::new(|| fy_syntax::parse(Prelude::NAME, Prelude::TEXT).unwrap());

    &MODULE
  }

  pub(crate) fn script() -> Script {
    Script {
      name: Self::NAME.into(),
      origin: Origin::Prelude,
      text: Self::TEXT.into(),
    }
  }
}
