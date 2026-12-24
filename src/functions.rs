use super::*;

pub fn arguments<'scope, const N: usize>(
  arguments: &[Handle<'scope>],
) -> Result<[Handle<'scope>; N]> {
  arguments.try_into().ok().context(error::Arguments {
    actual: arguments.len(),
    expected: N,
  })
}
