import type { Problem } from 'fy-wasm';

import { Trouble } from './trouble';

type Props = {
  execution: { output: string; problems: Problem[]; value?: string };
};

export function Output({ execution }: Props) {
  const { output, problems, value } = execution;

  return (
    <div className='p-5'>
      {output && <pre className='code text-cream'>{output.trimEnd()}</pre>}
      {value && <pre className='code text-haze'>{value}</pre>}
      <Trouble problems={problems} />
    </div>
  );
}
