use super::*;

#[derive(Debug)]
pub(crate) enum ExpressionKind {
  Access {
    name: usize,
    object: Box<Expression>,
  },
  And(Vec<Expression>),
  Assign {
    value: Box<Expression>,
    variable: Rc<Variable>,
  },
  AssignField {
    name: usize,
    object: Box<Expression>,
    value: Box<Expression>,
  },
  AssignGlobal {
    index: usize,
    value: Box<Expression>,
  },
  Binary {
    left: Box<Expression>,
    operator: Operator,
    right: Box<Expression>,
  },
  Bind {
    pattern: Pattern,
    value: Box<Expression>,
  },
  Block {
    expressions: Vec<Expression>,
    variables: Vec<Rc<Variable>>,
  },
  Call {
    arguments: Vec<(Argument, Expression)>,
    function: Box<Expression>,
  },
  Constant(Literal),
  Define {
    index: usize,
    once: bool,
    value: Box<Expression>,
  },
  For {
    body: Box<Expression>,
    list: Box<Expression>,
    pattern: Pattern,
  },
  Global(usize),
  If {
    otherwise: Box<Expression>,
    test: Box<Expression>,
    then: Box<Expression>,
  },
  Instance {
    fields: Vec<Expression>,
    structure: usize,
  },
  Interpolate(Vec<Expression>),
  Intrinsic {
    arguments: Vec<Expression>,
    intrinsic: Intrinsic,
  },
  Invoke {
    arguments: Vec<(Argument, Expression)>,
    name: usize,
    object: Box<Expression>,
  },
  Lambda(Lambda),
  Let {
    bindings: Vec<(Pattern, Expression)>,
    body: Box<Expression>,
  },
  List(Vec<(Argument, Expression)>),
  Loop(NamedLoop),
  Map(Vec<(Option<Literal>, Expression)>),
  Match {
    arms: Vec<(Pattern, Expression)>,
    value: Box<Expression>,
  },
  Or(Vec<Expression>),
  Structure {
    constructor: Lambda,
    structure: usize,
  },
  Test {
    structure: usize,
    value: Box<Expression>,
  },
  Try {
    body: Box<Expression>,
    catch: Vec<(Pattern, Expression)>,
    finally: Option<Box<Expression>>,
  },
  Variable(Rc<Variable>),
  While {
    body: Box<Expression>,
    test: Box<Expression>,
  },
  With {
    entries: Vec<(Option<Literal>, Expression)>,
    object: Box<Expression>,
  },
}
