use super::*;

impl Parser<'_> {
  fn arm(
    &mut self,
    bracket: Bracket,
    pattern: Option<Vec<Child>>,
    arrow: Child,
    children: &mut std::vec::IntoIter<Child>,
  ) -> Child {
    let span = arrow.span;

    let matched = pattern.is_some();

    let mut arm = pattern.unwrap_or_default();

    arm.push(arrow);

    let result = Self::take(children, &mut arm);

    if bracket != Bracket::Round || !matched || !result {
      self.error(SyntaxErrorKind::MisplacedArrow, span);
    }

    Child::node(SyntaxKind::Arm, Tag::Arm, arm)
  }

  pub(super) fn group(
    &mut self,
    bracket: Bracket,
    children: Vec<Child>,
  ) -> Vec<Child> {
    let mut output = Vec::<Child>::new();

    let mut previous = None::<usize>;

    let mut children = children.into_iter();

    while let Some(child) = children.next() {
      let child = match child.tag {
        Tag::Ampersand => self.spread(child, &mut children),
        Tag::Arrow => {
          let start = previous.filter(|index| {
            matches!(output[*index].tag, Tag::Datum | Tag::Error)
              && !matches!(
                output[*index].kind(),
                SyntaxKind::Pair | SyntaxKind::Spread
              )
          });

          let pattern = start.map(|start| output.split_off(start));

          self.arm(bracket, pattern, child, &mut children)
        }
        Tag::Label => self.pair(bracket, child, &mut children),
        Tag::Trivia => {
          output.push(child);
          continue;
        }
        Tag::Arm | Tag::Datum | Tag::Ellipsis | Tag::Error => {
          if child.tag == Tag::Ellipsis && previous.is_none() {
            self.error(SyntaxErrorKind::MisplacedEllipsis, child.span);
          }

          if bracket == Bracket::Curly
            && child.tag == Tag::Datum
            && child.kind() != SyntaxKind::Form
          {
            self.error(SyntaxErrorKind::MissingKey, child.span);
          }

          child
        }
      };

      previous = Some(output.len());

      output.push(child);
    }

    output
  }

  fn pair(
    &mut self,
    bracket: Bracket,
    label: Child,
    children: &mut std::vec::IntoIter<Child>,
  ) -> Child {
    let span = label.span;

    let symbol = match &label.element {
      NodeOrToken::Node(node) => !matches!(
        node.children().next().unwrap().kind(),
        kind if kind == SyntaxKind::Integer.into()
          || kind == SyntaxKind::String.into()
      ),
      NodeOrToken::Token(_) => unreachable!("labels are nodes"),
    };

    let mut pair = vec![label];

    let value = Self::take(children, &mut pair);

    match bracket {
      Bracket::Curly if !symbol && !value => {
        self.error(SyntaxErrorKind::MissingKey, span);
      }
      Bracket::Round if !symbol => {
        self.error(SyntaxErrorKind::UnexpectedLabel, span);
      }
      Bracket::Square => {
        self.error(SyntaxErrorKind::UnexpectedLabel, span);
      }
      Bracket::Curly | Bracket::Round => {}
    }

    Child::node(SyntaxKind::Pair, Tag::Datum, pair)
  }

  fn spread(
    &mut self,
    ampersand: Child,
    children: &mut std::vec::IntoIter<Child>,
  ) -> Child {
    let span = ampersand.span;

    let mut spread = vec![ampersand];

    if !Self::take(children, &mut spread) {
      self.error(SyntaxErrorKind::MisplacedSpread, span);
    }

    Child::node(SyntaxKind::Spread, Tag::Datum, spread)
  }

  fn take(
    children: &mut std::vec::IntoIter<Child>,
    output: &mut Vec<Child>,
  ) -> bool {
    let next = children
      .as_slice()
      .iter()
      .position(|child| child.tag != Tag::Trivia)
      .filter(|index| {
        matches!(children.as_slice()[*index].tag, Tag::Datum | Tag::Error)
      });

    let Some(next) = next else {
      return false;
    };

    output.extend(children.by_ref().take(next + 1));

    true
  }
}
