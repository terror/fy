import { readFileSync, readdirSync } from 'fs';
import path from 'path';
import type { Plugin } from 'vite';

import { parse } from './src/lib/docs.ts';

const ROOT = path.resolve(import.meta.dirname, '../docs');

const TEMPLATE = 'docs/index.html';

const escape = (text: string) =>
  text.replaceAll('&', '&amp;').replaceAll('"', '&quot;');

const load = () =>
  parse(
    Object.fromEntries(
      readdirSync(ROOT, { encoding: 'utf8', recursive: true })
        .filter((file) => file.endsWith('.md'))
        .map((file) => [file, readFileSync(path.join(ROOT, file), 'utf8')])
    )
  );

export function docs(): Plugin {
  let base = '/';

  return {
    name: 'docs',
    configResolved(config) {
      base = config.base;
    },
    configureServer(server) {
      server.middlewares.use((request, _, next) => {
        if (/^\/docs\/[^.?]*$/.test(request.url?.replace(base, '/') ?? '')) {
          request.url = `${base}${TEMPLATE}`;
        }

        next();
      });
    },
    generateBundle: {
      order: 'post',
      handler(_, bundle) {
        const template = bundle[TEMPLATE];

        if (template?.type !== 'asset') {
          throw new Error(`${TEMPLATE} was not built`);
        }

        for (const { detail, slug, title } of load().pages) {
          this.emitFile({
            fileName: `docs/${slug}/index.html`,
            source: String(template.source)
              .replace(/<title>[^<]*/, () => `<title>${escape(title)} · fy`)
              .replace(
                /(name="description"\s+content=")[^"]*/,
                (_, start) => start + escape(detail)
              ),
            type: 'asset',
          });
        }
      },
    },
  };
}
