use super::*;

#[derive(Debug)]
pub struct Prototype {
  pub calls: Vec<CallShape>,
  pub captures: Vec<Capture>,
  pub code: Vec<Instruction>,
  pub entries: Vec<Vec<MapEntry>>,
  pub labels: Vec<(usize, bool)>,
  pub locals: usize,
  pub name: String,
  pub names: Vec<usize>,
  pub positional: usize,
  pub rest: bool,
  pub script: Rc<Script>,
  pub spans: Vec<Span>,
}
