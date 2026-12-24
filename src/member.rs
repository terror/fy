use super::*;

#[derive(Clone)]
pub(crate) enum Member {
  Field {
    get: Native,
    set: Native,
  },
  Method(Native),
  Object {
    projection: Projection,
    type_id: TypeId,
    type_name: &'static str,
  },
}
