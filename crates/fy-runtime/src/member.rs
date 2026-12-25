use super::*;

#[derive(Clone)]
pub(crate) enum Member<C = ClassId> {
  Field { get: Native, set: Native },
  Method(Native),
  Object { class: C, projection: Projection },
}

impl Member {
  pub(crate) fn shape(&self) -> Shape {
    match self {
      Self::Field { .. } => Shape::Field,
      Self::Method(_) => Shape::Method,
      Self::Object { class, .. } => Shape::Object(class.index()),
    }
  }
}

impl<C> Member<C> {
  pub(crate) fn resolve(
    self,
    f: impl FnOnce(C) -> Result<ClassId>,
  ) -> Result<Member> {
    Ok(match self {
      Self::Field { get, set } => Member::Field { get, set },
      Self::Method(method) => Member::Method(method),
      Self::Object { class, projection } => Member::Object {
        class: f(class)?,
        projection,
      },
    })
  }
}
