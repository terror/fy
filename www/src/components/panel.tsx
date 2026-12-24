import type { ReactNode } from 'react';

type Props = { children: ReactNode; className?: string; title: string };

export function Panel({ children, className, title }: Props) {
  return (
    <div
      className={`bg-field border-line min-w-0 overflow-hidden rounded-[10px] border ${className ?? ''}`}
    >
      <p className='border-line text-haze border-b px-5 py-2.5 text-[14px]'>
        {title}
      </p>
      {children}
    </div>
  );
}
