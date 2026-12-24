import { Marked, type Token, type Tokens } from 'marked';

export type Page = {
  detail: string;
  path: string;
  slug: string;
  source: string;
  title: string;
};

export type Section = { name: string; pages: Page[] };

export type Docs = {
  detail: string;
  pages: Page[];
  sections: Section[];
  title: string;
};

const CONTENTS = 'README.md';

export const resolve = (from: string, href: string) => {
  const { hash, pathname } = new URL(href, `https://docs/${from}`);

  return { hash, path: pathname.slice(1) };
};

export const slug = (path: string) =>
  path === CONTENTS ? '' : path.replace(/\.md$/, '');

export const external = (href: string) => /^[a-z]+:/.test(href);

function check(files: Record<string, string>, pages: Page[]) {
  const listed = new Set([CONTENTS, ...pages.map(({ path }) => path)]);

  for (const [path, source] of Object.entries(files)) {
    if (!listed.has(path)) {
      throw new Error(`docs/${path} is not listed in docs/${CONTENTS}`);
    }

    const marked = new Marked();

    marked.walkTokens(marked.lexer(source), (token) => {
      if (token.type !== 'link' || external(token.href)) return;

      if (!(resolve(path, token.href).path in files)) {
        throw new Error(`docs/${path} links to missing page ${token.href}`);
      }
    });
  }
}

export function parse(files: Record<string, string>): Docs {
  const tokens = new Marked().lexer(files[CONTENTS]);

  const text = (type: string) =>
    (tokens.find((token) => token.type === type) as Tokens.Paragraph).text;

  const entry = (item: Tokens.ListItem): Page => {
    const [link, ...detail] = (item.tokens[0] as Tokens.Text).tokens as Token[];
    const { href, text } = link as Tokens.Link;
    const source = files[href];

    if (source === undefined) {
      throw new Error(`docs/${CONTENTS} lists missing page ${href}`);
    }

    return {
      detail: detail
        .map((token) => ('text' in token ? token.text : token.raw))
        .join('')
        .replace(/^:\s*/, '')
        .replaceAll('\n', ' '),
      path: href,
      slug: slug(href),
      source,
      title: text,
    };
  };

  const sections = tokens.flatMap((token, index): Section[] => {
    if (token.type !== 'heading' || token.depth !== 2) return [];

    const list = tokens
      .slice(index)
      .find(({ type }) => type === 'list') as Tokens.List;

    return [{ name: token.text, pages: list.items.map(entry) }];
  });

  const pages = sections.flatMap(({ pages }) => pages);

  check(files, pages);

  return { detail: text('paragraph'), pages, sections, title: text('heading') };
}
