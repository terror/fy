import { decode, encode } from './share';

export type Program = { input: string; source: string };

export async function pack({ input, source }: Program) {
  const parts = await Promise.all(
    (input ? [source, input] : [source]).map(encode)
  );

  return parts.join('.');
}

export async function unpack(hash: string): Promise<Program> {
  const [source, input = ''] = await Promise.all(hash.split('.').map(decode));

  return { input, source };
}
