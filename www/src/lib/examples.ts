const files = import.meta.glob<string>(
  ['../../../examples/*.fy', '!../../../examples/macros.fy'],
  { eager: true, import: 'default', query: '?raw' }
);

export const EXAMPLES = Object.entries(files).map(([path, source]) => ({
  name: path.replace(/^.*\/|\.fy$/g, ''),
  source,
}));

export const example = (name: string) =>
  EXAMPLES.find((example) => example.name === name)!.source;
