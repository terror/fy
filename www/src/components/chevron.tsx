export function Chevron({ className }: { className: string }) {
  return (
    <svg
      aria-hidden='true'
      className={`size-3 shrink-0 ${className}`}
      fill='none'
      stroke='currentColor'
      strokeLinecap='round'
      strokeLinejoin='round'
      strokeWidth='1.75'
      viewBox='0 0 12 12'
    >
      <path d='M2.5 4.5 6 8l3.5-3.5' />
    </svg>
  );
}
