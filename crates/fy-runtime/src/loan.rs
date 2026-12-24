use super::*;

pub(crate) struct Loan {
  pub(crate) name: NameId,
  pub(crate) type_id: TypeId,
  pub(crate) value: Option<&'static mut dyn Any>,
}

impl Loan {
  #[expect(unsafe_code)]
  pub(crate) unsafe fn new<T: 'static>(name: NameId, value: &mut T) -> Self {
    let value = value as &mut dyn Any;

    Self {
      name,
      type_id: TypeId::of::<T>(),
      value: Some(unsafe {
        mem::transmute::<&mut dyn Any, &'static mut dyn Any>(value)
      }),
    }
  }
}
