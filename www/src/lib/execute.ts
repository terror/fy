import type { Execution } from 'fy-wasm';

import type { Program } from './program';

type Message = { execution: Execution } | { output: string; seconds: number };

type Handlers = {
  onDone: (execution: Execution) => void;
  onOutput: (output: string) => void;
};

const LIMIT = 10_000;
const LONGEST = 2 ** 30;

export function execute(program: Program, { onDone, onOutput }: Handlers) {
  const worker = new Worker(new URL('./worker.ts', import.meta.url), {
    type: 'module',
  });

  let output = '';
  let timer = 0;

  const stop = () => {
    window.clearTimeout(timer);
    worker.terminate();
  };

  const fail = (message: string) => {
    stop();

    onDone({
      output,
      problems: [{ column: 0, end: 0, line: 0, message, start: 0 }],
      value: undefined,
    });
  };

  const watch = (pause: number) => {
    window.clearTimeout(timer);

    timer = window.setTimeout(
      () => fail('stopped after 10 seconds without a pause'),
      Math.min(LIMIT + pause, LONGEST)
    );
  };

  worker.onmessage = ({ data }: MessageEvent<Message>) => {
    if ('execution' in data) {
      stop();
      onDone(data.execution);
      return;
    }

    output = data.output;
    onOutput(output);
    watch(data.seconds * 1000);
  };

  worker.onerror = () => fail('the program crashed, which is a bug in fy');

  watch(0);
  worker.postMessage(program);

  return stop;
}
