import { encode } from '../lib/share';
import { BASE } from '../lib/site';
import { Code } from './code';

type Props = { output?: string; source: string };

export function Sample({ output, source }: Props) {
  const open = async () => {
    window.location.href = `${BASE}playground/#${await encode(`${source}\n`)}`;
  };

  return (
    <div className='bg-field border-line mt-6 rounded-[10px] border px-5 py-4'>
      <Code source={source} />
      {output && <pre className='code text-dim mt-3'>{output}</pre>}
      <button
        type='button'
        className='text-haze hover:text-glow mt-1 min-h-10 cursor-pointer text-[15px] font-semibold'
        onClick={open}
      >
        Try it
      </button>
    </div>
  );
}
