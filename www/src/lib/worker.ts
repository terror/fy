import init, { run } from 'fy-wasm';

self.onmessage = async ({ data }: MessageEvent<string>) => {
  await init();

  self.postMessage(run(data));
};
