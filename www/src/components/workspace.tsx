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
      <Panel defaultSize={wide ? '60%' : '50%'} id='program' minSize='20%'>
        <Pane title='Program'>{program}</Pane>
      </Panel>
      <Divider label='Resize program' />
      <Panel id='console' minSize='20%'>
        <Group orientation='vertical' {...inner}>
          <Panel defaultSize='65%' id='output' minSize='20%'>
            <Pane title='Output'>{output}</Pane>
          </Panel>
          <Divider label='Resize output' />
          <Panel id='input' minSize='20%'>
            <Pane title='Input'>{input}</Pane>
          </Panel>
        </Group>
      </Panel>
    </Group>
  );
}
