export function Logo({ className }: { className?: string }) {
  return (
    <svg
      aria-hidden='true'
      className={className}
      fill='none'
      stroke='currentColor'
      strokeWidth='10'
      viewBox='2 7 61 50'
    >
      <path d='M29 0Q0 32 29 64' />
      <path d='M2 25H29' />
      <path d='M43 0Q72 32 43 64' />
      <path d='M37 14Q37 35 59 35' />
    </svg>
  );
}
