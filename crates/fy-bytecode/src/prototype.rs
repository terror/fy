use super::*;

#[derive(Debug)]
pub struct Prototype {
  pub calls: Table<CallId, CallShape>,
  pub captures: Table<CaptureId, Capture>,
  pub code: Table<Address, Instruction>,
  pub entries: Table<EntriesId, Vec<MapEntry>>,
  pub free: Vec<NameId>,
  pub labels: Vec<(NameId, bool)>,
  pub locals: usize,
  pub name: String,
  pub names: Vec<NameId>,
  pub positional: usize,
  pub rest: bool,
  pub script: Rc<Script>,
  pub spans: Table<Address, Span>,
  pub toplevel: bool,
  pub variables: Vec<Local>,
}
