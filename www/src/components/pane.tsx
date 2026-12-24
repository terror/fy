import { type ReactNode, useState } from 'react';
import { Panel, usePanelRef } from 'react-resizable-panels';

import { Chevron } from './chevron';

const FOLDED = 38;

type Props = {
  children: ReactNode;
  defaultSize?: string;
  id: string;
  sideways?: boolean;
  title: string;
};

export function Pane({ children, defaultSize, id, sideways, title }: Props) {
  const panel = usePanelRef();
  const [folded, setFolded] = useState(false);

  const strip = sideways && folded;

  return (
    <Panel
      collapsedSize={FOLDED}
      collapsible
      defaultSize={defaultSize}
      id={id}
      minSize='20%'
      onResize={({ inPixels }) => setFolded(inPixels <= FOLDED + 1)}
      panelRef={panel}
    >
      <section
        aria-label={title}
        className='flex h-full min-h-0 min-w-0 flex-col'
      >
        <h2 className={strip ? 'h-full' : 'shrink-0'}>
          <button
            type='button'
            aria-expanded={!folded}
            className={`text-haze hover:text-cream hover:bg-raised flex w-full cursor-pointer items-center gap-2 text-[14px] focus-visible:-outline-offset-2 ${strip ? 'h-full flex-col px-0 py-3' : 'border-line h-[38px] justify-between border-b px-5'}`}
            onClick={() =>
              folded ? panel.current?.expand() : panel.current?.collapse()
            }
          >
            <span
              className={strip ? 'order-last [writing-mode:vertical-rl]' : ''}
            >
              {title}
            </span>
            <Chevron
              className={
                sideways
                  ? folded
                    ? '-rotate-90'
                    : 'rotate-90'
                  : folded
                    ? '-rotate-90'
                    : ''
              }
            />
          </button>
        </h2>
        <div
          className={`min-h-0 flex-1 overflow-auto ${folded ? 'hidden' : ''}`}
        >
          {children}
        </div>
      </section>
    </Panel>
  );
}
