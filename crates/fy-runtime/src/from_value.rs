use super::*;

pub trait FromValue: Sized {
  fn from_value(handle: Handle, scope: &mut Scope) -> Result<Self>;
}

impl FromValue for String {
  fn from_value(handle: Handle, scope: &mut Scope) -> Result<Self> {
    if let Unpacked::Object(address) = scope.resolve(handle).unpack()
      && let Object::String(string) = scope.vm.store.heap.get(address)
    {
      Ok(string.into())
    } else {
      Err(scope.unexpected_kind(Kind::String, handle))
    }
  }
}

impl FromValue for bool {
  fn from_value(handle: Handle, scope: &mut Scope) -> Result<Self> {
    if let Unpacked::Boolean(value) = scope.resolve(handle).unpack() {
      Ok(value)
    } else {
      Err(scope.unexpected_kind(Kind::Boolean, handle))
    }
  }
}

impl FromValue for f64 {
  fn from_value(handle: Handle, scope: &mut Scope) -> Result<Self> {
    let number = Number::from_value(handle, scope)?;

    let value = number.to_float();

    ensure! {
      value.is_nan()
        || number.compare(Number::Float(value)) == Some(Ordering::Equal),
      error::Inexact { value: number.to_string() },
    }

    Ok(value)
  }
}

impl FromValue for i64 {
  fn from_value(handle: Handle, scope: &mut Scope) -> Result<Self> {
    match scope.resolve(handle).unpack() {
      Unpacked::Integer(value) => Ok(value),
      Unpacked::Object(address)
        if let Object::Integer(value) = scope.vm.store.heap.get(address) =>
      {
        Ok(value)
      }
      _ => Err(scope.unexpected_kind(Kind::Integer, handle)),
    }
  }
}

impl<T: FromValue + Present> FromValue for Option<T> {
  fn from_value(handle: Handle, scope: &mut Scope) -> Result<Self> {
    if scope.kind(handle) == Kind::Nil {
      Ok(None)
    } else {
      T::from_value(handle, scope).map(Some)
    }
  }
}

impl<T: FromValue> FromValue for Vec<T> {
  fn from_value(handle: Handle, scope: &mut Scope) -> Result<Self> {
    scope.scope(|scope| {
      let value = scope.resolve(handle);

      let list = scope.push(value);

      let mut items = Vec::new();

      while let Some((first, rest)) = scope.pair(list)? {
        scope.replace(list, rest);

        items.push(scope.scope(|scope| {
          let first = scope.push(first);

          T::from_value(first, scope)
        })?);
      }

      Ok(items)
    })
  }
}

macro_rules! integers {
  ($($integer:ty),*) => {
    $(
      impl FromValue for $integer {
        fn from_value(handle: Handle, scope: &mut Scope) -> Result<Self> {
          let value = i64::from_value(handle, scope)?;

          Self::try_from(value).ok().context(error::IntegerRange {
            target: stringify!($integer),
            value,
          })
        }
      }
    )*
  };
}

integers!(i8, i16, i32, isize, u8, u16, u32, u64, usize);
