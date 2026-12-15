import { useEffect, useState } from 'react';

export function JsonEditor({
  value,
  onChange,
  readOnly = false,
  rows = 8,
}: {
  value: unknown;
  onChange?: (parsed: unknown, valid: boolean) => void;
  readOnly?: boolean;
  rows?: number;
}) {
  const [text, setText] = useState(() => JSON.stringify(value, null, 2));
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    setText(JSON.stringify(value, null, 2));
    setError(null);
  }, [value]);

  const handleChange = (next: string) => {
    setText(next);
    try {
      const parsed = JSON.parse(next);
      setError(null);
      onChange?.(parsed, true);
    } catch (err) {
      setError((err as Error).message);
      onChange?.(null, false);
    }
  };

  return (
    <div className="space-y-1">
      <textarea
        rows={rows}
        readOnly={readOnly}
        value={text}
        onChange={(e) => handleChange(e.target.value)}
        className="w-full rounded-md border border-slate-300 bg-slate-50 p-2.5 font-mono text-xs text-slate-900 focus:border-sky-500 focus:outline-none focus:ring-1 focus:ring-sky-500 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
        spellCheck={false}
      />
      {error && <p className="text-xs text-rose-600 dark:text-rose-400">Invalid JSON: {error}</p>}
    </div>
  );
}

