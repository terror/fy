import type { Execution } from 'fy-wasm';
import { useCallback, useEffect, useRef, useState } from 'react';

import { execute } from './execute';
import type { Program } from './program';

export function useExecution() {
  const [execution, setExecution] = useState<Execution>();
  const [busy, setBusy] = useState(false);
  const halt = useRef<() => void>(undefined);

  const stop = useCallback(() => {
    halt.current?.();
    halt.current = undefined;
    setBusy(false);
  }, []);

  const reset = useCallback(() => {
    stop();
    setExecution(undefined);
  }, [stop]);

  const start = useCallback(
    (program: Program, onDone?: (execution: Execution) => void) => {
      stop();
      setBusy(true);

      halt.current = execute(program, {
        onDone: (execution) => {
          setBusy(false);
          setExecution(execution);
          onDone?.(execution);
        },
        onOutput: (output) =>
          setExecution({ output, problems: [], value: undefined }),
      });
    },
    [stop]
  );

  useEffect(() => () => halt.current?.(), []);

  return { busy, execution, reset, start, stop };
}
