import { encode } from '../lib/share';
import { BASE } from '../lib/site';
import { Code } from './code';

type Props = { output?: string; source: string };

export function Sample({ output, source }: Props) {
  const open = async () => {
    window.location.href = `${BASE}playground/#${await encode(`${source}\n`)}`;
  };

  return (
    <div className='bg-field border-line text-cream mt-6 overflow-hidden rounded-[10px] border'>
      <Code className='p-5' source={source} />
      <div className='border-line flex items-end justify-between gap-4 border-t py-2 pr-2 pl-5'>
        <pre className='code text-haze min-w-0 self-center py-1.5'>
          {output}
        </pre>
        <button
          type='button'
          className='text-haze hover:text-cream hover:bg-raised min-h-9 shrink-0 cursor-pointer rounded-[6px] px-3 text-[14px] font-semibold'
          onClick={open}
        >
          Try it
        </button>
      </div>
    </div>
  );
}
