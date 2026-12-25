use super::*;

pub(crate) struct Loan {
  pub(crate) class: ClassId,
  pub(crate) name: NameId,
  pub(crate) value: Option<&'static mut dyn Any>,
}

impl Loan {
  #[expect(unsafe_code)]
  pub(crate) unsafe fn new<T: 'static>(
    class: ClassId,
    name: NameId,
    value: &mut T,
  ) -> Self {
    let value = value as &mut dyn Any;

    Self {
      class,
      name,
      value: Some(unsafe {
        mem::transmute::<&mut dyn Any, &'static mut dyn Any>(value)
      }),
    }
  }
}
