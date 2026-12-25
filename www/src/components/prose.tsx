import { Marked, type Tokens } from 'marked';
import { useMemo } from 'react';

import { type Page, external, resolve, slug } from '../lib/docs';
import { url } from '../lib/route';
import { Code } from './code';
import { Sample } from './sample';

const anchor = (text: string) =>
  text
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-|-$/g, '');

const visible = (source: string) =>
  source
    .split('\n')
    .filter((line) => !/^#( |$)/.test(line))
    .join('\n')
    .trim();

const renderer = (page: Page) =>
  new Marked({
    renderer: {
      heading({ depth, text, tokens }) {
        return `<h${depth} id="${anchor(text)}">${this.parser.parseInline(tokens)}</h${depth}>`;
      },
      link({ href, tokens }) {
        const text = this.parser.parseInline(tokens);

        if (external(href)) return `<a href="${href}">${text}</a>`;

        const { hash, path } = resolve(page.path, href);

        return `<a href="${url(slug(path))}${hash}">${text}</a>`;
      },
      table(token) {
        const row = (cells: Tokens.TableCell[], tag: string) =>
          `<tr>${cells
            .map(
              ({ tokens }) =>
                `<${tag}>${this.parser.parseInline(tokens)}</${tag}>`
            )
            .join('')}</tr>`;

        return `<div class="scrollable"><table><thead>${row(token.header, 'th')}</thead><tbody>${token.rows
          .map((cells) => row(cells, 'td'))
          .join('')}</tbody></table></div>`;
      },
    },
  });

export function Prose({ page }: { page: Page }) {
  const blocks = useMemo(() => {
    const marked = renderer(page);

    return marked
      .lexer(page.source)
      .filter(({ type }) => type !== 'space')
      .map((token) => {
        if (token.type !== 'code') return { html: marked.parser([token]) };

        const { lang = '', text } = token as Tokens.Code;

        return { language: lang.split(',')[0], source: text };
      });
  }, [page]);

  return (
    <article className='prose'>
      {blocks.map((block, index) => {
        if (block.html !== undefined) {
          return (
            <div
              key={index}
              className='contents'
              dangerouslySetInnerHTML={{ __html: block.html }}
            />
          );
        }

        const { language, source } = block;

        if (language === 'output') return null;

        if (language !== 'fy') {
          return (
            <Code
              key={index}
              className='bg-field border-line text-cream mt-6 rounded-[10px] border p-5'
              language={language}
              source={visible(source)}
            />
          );
        }

        const next = blocks[index + 1];

        return (
          <Sample
            key={index}
            output={next?.language === 'output' ? next.source : undefined}
            source={source}
          />
        );
      })}
    </article>
  );
}
