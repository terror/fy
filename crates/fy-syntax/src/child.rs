use super::*;

#[derive(Debug)]
pub(crate) struct Child {
  pub(crate) element: GreenElement,
  pub(crate) span: Span,
  pub(crate) tag: Tag,
}

impl Child {
  pub(crate) fn kind(&self) -> SyntaxKind {
    <Language as rowan::Language>::kind_from_raw(match &self.element {
      NodeOrToken::Node(node) => node.kind(),
      NodeOrToken::Token(token) => token.kind(),
    })
  }

  pub(crate) fn node(kind: SyntaxKind, tag: Tag, children: Vec<Self>) -> Self {
    let start = children.first().map_or(0, |child| child.span.start);
    let end = children.last().map_or(0, |child| child.span.end);

    Self {
      element: NodeOrToken::Node(GreenNode::new(
        kind.into(),
        children
          .into_iter()
          .map(|child| child.element)
          .collect::<Vec<GreenElement>>(),
      )),
      span: Span::new(start, end),
      tag,
    }
  }
}
