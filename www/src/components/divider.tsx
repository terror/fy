import { Separator } from 'react-resizable-panels';

export function Divider({ label }: { label: string }) {
  return <Separator aria-label={label} className='divider' />;
}
