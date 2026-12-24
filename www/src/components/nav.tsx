import { BASE, REPOSITORY } from '../lib/site';
import { Logo } from './logo';

const LINKS = [
  ['playground', 'Playground'],
  ['docs', 'Docs'],
  ['changelog', 'Changelog'],
] as const;

type Props = {
  current?: (typeof LINKS)[number][0];
};

export function Nav({ current }: Props) {
  return (
    <nav className='mx-auto flex h-16 max-w-[1080px] items-center justify-between gap-4 px-5'>
      <a
        href={BASE}
        aria-label='fy home'
        className='flex min-h-11 items-center gap-2 text-[20px] font-bold'
      >
        <Logo size={20} />
        fy
      </a>
      <div className='text-haze flex items-center gap-1 text-[15px] sm:gap-3'>
        {LINKS.map(([path, name]) => (
          <a
            key={path}
            href={`${BASE}${path}/`}
            aria-current={current === path ? 'page' : undefined}
            className={`hover:text-cream aria-[current]:text-cream flex min-h-11 items-center px-2 ${path === 'changelog' ? 'max-sm:hidden' : ''}`}
          >
            {name}
          </a>
        ))}
        <a
          href={REPOSITORY}
          className='hover:text-cream flex min-h-11 items-center px-2'
        >
          GitHub
        </a>
      </div>
    </nav>
  );
}
