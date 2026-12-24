export function Logo({ busy, size }: { busy?: boolean; size: number }) {
  return (
    <span
      aria-hidden='true'
      className='logo'
      data-busy={busy ? '' : undefined}
      style={{ fontSize: size }}
    >
      <span className='logo-wing'>(</span>
      <span className='logo-light' />
      <span className='logo-wing'>)</span>
    </span>
  );
}
