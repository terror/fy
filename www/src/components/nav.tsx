import { BASE, REPOSITORY } from '../lib/site';
import { Logo } from './logo';

const LINKS = [
  ['playground', 'Playground'],
  ['docs', 'Docs'],
  ['changelog', 'Changelog'],
] as const;

type Props = {
  current?: (typeof LINKS)[number][0];
  dusk?: boolean;
};

export function Nav({ current, dusk }: Props) {
  return (
    <nav
      className={`relative z-20 mx-auto flex h-16 max-w-[1180px] items-center justify-between gap-4 px-5 ${dusk ? 'text-plum' : 'text-cream'}`}
    >
      <a
        href={BASE}
        aria-label='fy home'
        className='flex min-h-11 items-center gap-2 text-[22px] font-extrabold'
      >
        <Logo size={24} />
        fy
      </a>
      <div className='flex items-center gap-1 text-[15px] font-semibold sm:gap-3'>
        {LINKS.map(([path, name]) => (
          <a
            key={path}
            href={`${BASE}${path}/`}
            aria-current={current === path ? 'page' : undefined}
            className={`flex min-h-11 items-center px-2 underline-offset-8 hover:underline aria-[current]:underline ${path === 'changelog' ? 'max-sm:hidden' : ''}`}
          >
            {name}
          </a>
        ))}
        <a
          href={REPOSITORY}
          className='flex min-h-11 items-center px-2 underline-offset-8 hover:underline'
        >
          GitHub
        </a>
      </div>
    </nav>
  );
}
