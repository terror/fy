export function Logo({ size }: { size: number }) {
  return (
    <span aria-hidden='true' className='logo' style={{ fontSize: size }}>
      (<span className='logo-light' />)
    </span>
  );
}
