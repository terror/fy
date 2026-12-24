const sources = import.meta.glob<string>(
  ['../../../examples/*.fy', '!../../../examples/macros.fy'],
  { eager: true, import: 'default', query: '?raw' }
);

const inputs = import.meta.glob<string>('../../../examples/*.txt', {
  eager: true,
  import: 'default',
  query: '?raw',
});

export const EXAMPLES = Object.entries(sources).map(([path, source]) => ({
  input: inputs[path.replace(/fy$/, 'txt')] ?? '',
  name: path.replace(/^.*\/|\.fy$/g, ''),
  source,
}));

export const example = (name: string) =>
  EXAMPLES.find((example) => example.name === name)!;
