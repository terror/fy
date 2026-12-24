import type { Problem } from 'fy-wasm';

export function Trouble({ problems }: { problems: Problem[] }) {
  return (
    <ul
      role='status'
      className='text-rose mono text-[14px] leading-[1.6] not-first:not-empty:mt-2'
    >
      {problems.map(({ column, line, message }, index) => (
        <li key={index}>
          {line > 0 && (
            <span className='text-haze'>
              {line}:{column}{' '}
            </span>
          )}
          {message}
        </li>
      ))}
    </ul>
  );
}
