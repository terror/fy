import init from 'fy-wasm';
import { useEffect, useState } from 'react';

let loading: Promise<unknown> | undefined;

export const load = () => (loading ??= init());

export function useWasm() {
  const [ready, setReady] = useState(false);

  useEffect(() => {
    let active = true;

    load().then(() => active && setReady(true));

    return () => {
      active = false;
    };
  }, []);

  return ready;
}
