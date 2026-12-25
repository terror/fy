use super::*;

#[derive(Debug)]
pub(crate) enum ExpressionKind {
  Access {
    name: NameId,
    object: Box<Expression>,
  },
  And(Vec<Expression>),
  Assign {
    value: Box<Expression>,
    variable: Rc<Variable>,
  },
  AssignField {
    name: NameId,
    object: Box<Expression>,
    value: Box<Expression>,
  },
  AssignGlobal {
    index: GlobalId,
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
    index: GlobalId,
    once: bool,
    value: Box<Expression>,
  },
  Fold {
    arguments: Vec<Expression>,
    operator: Operator,
  },
  For {
    body: Box<Expression>,
    list: Box<Expression>,
    pattern: Pattern,
  },
  Global(GlobalId),
  If {
    otherwise: Box<Expression>,
    test: Box<Expression>,
    then: Box<Expression>,
  },
  Instance {
    fields: Vec<Expression>,
    structure: StructureId,
  },
  Interpolate(Vec<Expression>),
  Intrinsic {
    arguments: Vec<Expression>,
    intrinsic: Intrinsic,
  },
  Invoke {
    arguments: Vec<(Argument, Expression)>,
    name: NameId,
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
    structure: StructureId,
  },
  Test {
    structure: StructureId,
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
