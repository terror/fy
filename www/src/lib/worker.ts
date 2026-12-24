import init, { stream } from 'fy-wasm';

import type { Program } from './program';

const cell = (() => {
  try {
    const memory = new WebAssembly.Memory({
      initial: 1,
      maximum: 1,
      shared: true,
    });

    return new Int32Array(memory.buffer);
  } catch {
    return undefined;
  }
})();

const pause = (milliseconds: number) => {
  if (cell) {
    Atomics.wait(cell, 0, 0, milliseconds);
    return;
  }

  const end = performance.now() + milliseconds;

  while (performance.now() < end);
};

self.onmessage = async ({ data }: MessageEvent<Program>) => {
  await init();

  const execution = stream(
    data.source,
    data.input,
    (output: string, seconds: number) => {
      self.postMessage({ output, seconds });
      pause(seconds * 1000);
    }
  );

  self.postMessage({ execution });
};
