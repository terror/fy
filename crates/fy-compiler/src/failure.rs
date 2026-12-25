use super::*;

#[derive(Debug)]
pub enum Failure<E> {
  Compile(Vec<CompileError>),
  Import(Span, E),
}
