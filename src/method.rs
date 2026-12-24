use super::*;

pub trait Method<T, Signature>: 'static {
  fn call<'scope>(
    &self,
    scope: &mut Scope<'scope, '_>,
    receiver: Handle<'scope>,
    arguments: &[Handle<'scope>],
  ) -> Result<Handle<'scope>>;
}

macro_rules! method {
  ($($variable:ident: $argument:ident),*) => {
    impl<F, T, Output, $($argument),*>
      Method<T, fn($($argument),*) -> Output> for F
    where
      F: Fn(&mut T, $($argument),*) -> Output + 'static,
      T: 'static,
      Output: IntoValue,
      $($argument: FromValue),*
    {
      fn call<'scope>(
        &self,
        scope: &mut Scope<'scope, '_>,
        receiver: Handle<'scope>,
        arguments: &[Handle<'scope>],
      ) -> Result<Handle<'scope>> {
        let [$($variable),*] = crate::arguments(arguments)?;

        $(let $variable = $argument::from_value($variable, scope)?;)*

        scope
          .borrow(receiver, |value, _| self(value, $($variable),*))?
          .into_value(scope)
      }
    }
  };
}

method!();
method!(a: A);
method!(a: A, b: B);
method!(a: A, b: B, c: C);
method!(a: A, b: B, c: C, d: D);
