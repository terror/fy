use super::*;

pub trait IntoValue {
  fn into_value<'scope>(
    self,
    scope: &mut Scope<'scope, '_>,
  ) -> Result<Handle<'scope>>;
}

impl IntoValue for &str {
  fn into_value<'scope>(
    self,
    scope: &mut Scope<'scope, '_>,
  ) -> Result<Handle<'scope>> {
    Ok(scope.allocate(Header::String(self.len()), |_| Object::String(self)))
  }
}

impl IntoValue for () {
  fn into_value<'scope>(
    self,
    scope: &mut Scope<'scope, '_>,
  ) -> Result<Handle<'scope>> {
    Ok(scope.push(Value::NIL))
  }
}

impl IntoValue for String {
  fn into_value<'scope>(
    self,
    scope: &mut Scope<'scope, '_>,
  ) -> Result<Handle<'scope>> {
    self.as_str().into_value(scope)
  }
}

impl IntoValue for bool {
  fn into_value<'scope>(
    self,
    scope: &mut Scope<'scope, '_>,
  ) -> Result<Handle<'scope>> {
    Ok(scope.push(Value::boolean(self)))
  }
}

impl IntoValue for f64 {
  fn into_value<'scope>(
    self,
    scope: &mut Scope<'scope, '_>,
  ) -> Result<Handle<'scope>> {
    Ok(scope.push(Value::float(self)))
  }
}

impl IntoValue for i64 {
  fn into_value<'scope>(
    self,
    scope: &mut Scope<'scope, '_>,
  ) -> Result<Handle<'scope>> {
    Ok(match Value::integer(self) {
      Some(value) => scope.push(value),
      None => scope.allocate(Header::Integer, |_| Object::Integer(self)),
    })
  }
}

impl<T: IntoValue + Present> IntoValue for Option<T> {
  fn into_value<'scope>(
    self,
    scope: &mut Scope<'scope, '_>,
  ) -> Result<Handle<'scope>> {
    match self {
      Some(value) => value.into_value(scope),
      None => ().into_value(scope),
    }
  }
}

impl<T, E> IntoValue for Result<T, E>
where
  T: IntoValue,
  E: Into<Box<dyn std::error::Error>>,
{
  fn into_value<'scope>(
    self,
    scope: &mut Scope<'scope, '_>,
  ) -> Result<Handle<'scope>> {
    match self {
      Ok(value) => value.into_value(scope),
      Err(error) => Err(match error.into().downcast::<Error>() {
        Ok(error) => *error,
        Err(error) => error::Host {
          message: error.to_string(),
        }
        .build(),
      }),
    }
  }
}

impl<T: IntoValue> IntoValue for Vec<T> {
  fn into_value<'scope>(
    self,
    scope: &mut Scope<'scope, '_>,
  ) -> Result<Handle<'scope>> {
    scope.escape(|scope| {
      let items = self
        .into_iter()
        .map(|item| item.into_value(scope))
        .collect::<Result<Vec<Handle>>>()?;

      Ok(scope.list(&items))
    })
  }
}

macro_rules! integers {
  ($($integer:ty),*) => {
    $(
      impl IntoValue for $integer {
        fn into_value<'scope>(
          self,
          scope: &mut Scope<'scope, '_>,
        ) -> Result<Handle<'scope>> {
          i64::try_from(self)
            .ok()
            .context(error::IntegerRange {
              target: "i64",
              value: i128::try_from(self).unwrap(),
            })?
            .into_value(scope)
        }
      }
    )*
  };
}

integers!(i8, i16, i32, isize, u8, u16, u32, u64, usize);
