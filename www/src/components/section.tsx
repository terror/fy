import type { ReactNode } from 'react';

type Props = { children: ReactNode; text: string; title: string };

export function Section({ children, text, title }: Props) {
  return (
    <section>
      <h2 className='shout max-w-[16ch] text-[clamp(38px,6vw,68px)]'>
        {title}
      </h2>
      <p className='text-haze mt-5 max-w-[56ch] text-[18px] leading-[1.6] text-pretty'>
        {text}
      </p>
      <div className='mt-10'>{children}</div>
    </section>
  );
}
