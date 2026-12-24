import init, { run } from 'fy-wasm';

import type { Program } from './program';

self.onmessage = async ({ data }: MessageEvent<Program>) => {
  await init();

  self.postMessage(run(data.source, data.input));
};
