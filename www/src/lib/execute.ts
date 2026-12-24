import type { Execution } from 'fy-wasm';

import type { Program } from './program';

const LIMIT = 10_000;

const failure = (message: string): Execution => ({
  output: '',
  problems: [{ column: 0, end: 0, line: 0, message, start: 0 }],
  value: undefined,
});

export function execute(program: Program): Promise<Execution> {
  const worker = new Worker(new URL('./worker.ts', import.meta.url), {
    type: 'module',
  });

  return new Promise<Execution>((resolve) => {
    const timer = window.setTimeout(
      () => resolve(failure('stopped after 10 seconds')),
      LIMIT
    );

    worker.onmessage = ({ data }: MessageEvent<Execution>) => {
      window.clearTimeout(timer);
      resolve(data);
    };

    worker.onerror = () => {
      window.clearTimeout(timer);
      resolve(failure('the program crashed, which is a bug in fy'));
    };

    worker.postMessage(program);
  }).finally(() => worker.terminate());
}
