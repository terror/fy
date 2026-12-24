const pipe = async (
  bytes: Uint8Array<ArrayBuffer>,
  stream: CompressionStream | DecompressionStream
) =>
  new Uint8Array(
    await new Response(
      new Blob([bytes]).stream().pipeThrough(stream)
    ).arrayBuffer()
  );

export async function encode(source: string) {
  const bytes = await pipe(
    new TextEncoder().encode(source),
    new CompressionStream('deflate-raw')
  );

  return btoa(String.fromCharCode(...bytes))
    .replaceAll('+', '-')
    .replaceAll('/', '_')
    .replaceAll('=', '');
}

export async function decode(hash: string) {
  const text = atob(hash.replaceAll('-', '+').replaceAll('_', '/'));

  return new TextDecoder().decode(
    await pipe(
      Uint8Array.from(text, (c) => c.charCodeAt(0)),
      new DecompressionStream('deflate-raw')
    )
  );
}
