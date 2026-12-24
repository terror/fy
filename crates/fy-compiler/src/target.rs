#[derive(Clone, Copy, Debug)]
pub enum Target {
  Local(u16),
  Stack,
}
