pub trait Present {}

impl Present for &str {}
impl Present for String {}
impl Present for bool {}
impl Present for f64 {}
impl<T> Present for Vec<T> {}

macro_rules! integers {
  ($($integer:ty),*) => {
    $(impl Present for $integer {})*
  };
}

integers!(i8, i16, i32, i64, isize, u8, u16, u32, u64, usize);
