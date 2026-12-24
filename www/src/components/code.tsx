import { tokenize } from '../lib/tokenize';

type Props = { className?: string; language?: string; source: string };

export function Code({ className, language, source }: Props) {
  return (
    <pre className={`code ${className ?? ''}`}>
      <code>
        {tokenize(source.trimEnd(), language).map(({ kind, text }, index) =>
          kind ? (
            <span key={index} className={`tok-${kind}`}>
              {text}
            </span>
          ) : (
            text
          )
        )}
      </code>
    </pre>
  );
}
