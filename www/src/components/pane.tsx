import type { ReactNode } from 'react';

type Props = { children: ReactNode; title: string };

export function Pane({ children, title }: Props) {
  return (
    <section
      aria-label={title}
      className='flex h-full min-h-0 min-w-0 flex-col'
    >
      <h2 className='border-line text-haze shrink-0 border-b px-5 py-2 text-[14px]'>
        {title}
      </h2>
      <div className='min-h-0 flex-1 overflow-auto'>{children}</div>
    </section>
  );
}
