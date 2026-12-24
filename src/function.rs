use super::*;

pub trait Function<Signature>: 'static {
  fn call<'scope>(
    &self,
    scope: &mut Scope<'scope, '_>,
    arguments: &[Handle<'scope>],
  ) -> Result<Handle<'scope>>;
}

macro_rules! function {
  ($($variable:ident: $argument:ident),*) => {
    impl<F, Output, $($argument),*> Function<fn($($argument),*) -> Output>
      for F
    where
      F: Fn($($argument),*) -> Output + 'static,
      Output: IntoValue,
      $($argument: FromValue),*
    {
      fn call<'scope>(
        &self,
        scope: &mut Scope<'scope, '_>,
        arguments: &[Handle<'scope>],
      ) -> Result<Handle<'scope>> {
        let [$($variable),*] = crate::arguments(arguments)?;

        $(let $variable = $argument::from_value($variable, scope)?;)*

        self($($variable),*).into_value(scope)
      }
    }
  };
}

function!();
function!(a: A);
function!(a: A, b: B);
function!(a: A, b: B, c: C);
function!(a: A, b: B, c: C, d: D);
