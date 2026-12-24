import type { ReactNode } from 'react';
import { Group, Panel, useDefaultLayout } from 'react-resizable-panels';

import { useWide } from '../lib/wide';
import { Divider } from './divider';
import { Pane } from './pane';

type Props = { input: ReactNode; output: ReactNode; program: ReactNode };

export function Workspace({ input, output, program }: Props) {
  const wide = useWide();
  const orientation = wide ? 'horizontal' : 'vertical';

  const outer = useDefaultLayout({ id: `fy-workspace-${orientation}` });
  const inner = useDefaultLayout({ id: `fy-console-${orientation}` });

  return (
    <Group
      key={orientation}
      className='bg-field border-line min-h-0 flex-1 rounded-[10px] border'
      orientation={orientation}
      {...outer}
    >
      <Pane
        defaultSize={wide ? '60%' : '50%'}
        id='program'
        sideways={wide}
        title='Program'
      >
        {program}
      </Pane>
      <Divider label='Resize program' />
      <Panel id='console' minSize='20%'>
        <Group orientation='vertical' {...inner}>
          <Pane defaultSize='65%' id='output' title='Output'>
            {output}
          </Pane>
          <Divider label='Resize output' />
          <Pane id='input' title='Input'>
            {input}
          </Pane>
        </Group>
      </Panel>
    </Group>
  );
}
