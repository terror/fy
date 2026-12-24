import { Marked, type Tokens } from 'marked';

import source from '../../../CHANGELOG.md?raw';

export type Release = {
  groups: { items: string[]; name: string }[];
  name: string;
};

export function releases(markdown: string): Release[] {
  const marked = new Marked();

  return marked.lexer(markdown).reduce<Release[]>((releases, token) => {
    if (token.type === 'heading' && token.depth === 2) {
      return [
        ...releases,
        { groups: [], name: marked.parseInline(token.text) as string },
      ];
    }

    const release = releases.at(-1);

    if (token.type === 'heading' && token.depth === 3) {
      release?.groups.push({ items: [], name: token.text });
    }

    if (token.type === 'list') {
      release?.groups
        .at(-1)
        ?.items.push(
          ...(token as Tokens.List).items.map(
            ({ text }) => marked.parseInline(text) as string
          )
        );
    }

    return releases;
  }, []);
}

export const RELEASES = releases(source);
