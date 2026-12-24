import { parse } from './docs';

const ROOT = '../../../docs/';

const files = import.meta.glob<string>('../../../docs/**/*.md', {
  eager: true,
  import: 'default',
  query: '?raw',
});

export const DOCS = parse(
  Object.fromEntries(
    Object.entries(files).map(([path, source]) => [
      path.slice(ROOT.length),
      source,
    ])
  )
);
