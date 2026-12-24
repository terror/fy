import type { ReactNode } from 'react';

type Props = { children: ReactNode; text: string; title: string };

export function Section({ children, text, title }: Props) {
  return (
    <section>
      <h2 className='heading text-[clamp(26px,3vw,32px)]'>{title}</h2>
      <p className='text-haze mt-3 max-w-[62ch] text-[17px] leading-[1.6] text-pretty'>
        {text}
      </p>
      <div className='mt-8'>{children}</div>
    </section>
  );
}
