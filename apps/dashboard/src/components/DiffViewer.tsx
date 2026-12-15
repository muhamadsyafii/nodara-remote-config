import { Badge } from '@/components/ui';
import type { DiffEntry } from '@/types/api';

export function DiffViewer({ entries }: { entries: DiffEntry[] }) {
  if (!entries.length) {
    return <p className="text-xs text-slate-500">No parameter changes to display.</p>;
  }

  return (
    <div className="divide-y divide-slate-200 rounded-md border border-slate-200 font-mono text-xs dark:divide-slate-800 dark:border-slate-800">
      {entries.map((entry) => {
        const bg =
          entry.kind === 'ADDED'
            ? 'bg-emerald-50/60 dark:bg-emerald-950/20'
            : entry.kind === 'REMOVED'
              ? 'bg-rose-50/60 dark:bg-rose-950/20'
              : entry.kind === 'MODIFIED'
                ? 'bg-amber-50/60 dark:bg-amber-950/20'
                : '';
        const variant =
          entry.kind === 'ADDED'
            ? 'success'
            : entry.kind === 'REMOVED'
              ? 'danger'
              : entry.kind === 'MODIFIED'
                ? 'warning'
                : 'neutral';

        return (
          <div key={entry.key} className={`flex flex-col gap-1 px-3 py-2 ${bg}`}>
            <div className="flex items-center justify-between gap-2">
              <span className="font-semibold text-slate-900 dark:text-slate-100">{entry.key}</span>
              <Badge variant={variant}>{entry.kind}</Badge>
            </div>
            {entry.kind === 'MODIFIED' && (
              <div className="grid grid-cols-1 gap-1 sm:grid-cols-2">
                <div className="rounded bg-rose-100/60 px-2 py-1 text-rose-800 dark:bg-rose-950/40 dark:text-rose-300 overflow-x-auto">
                  - {JSON.stringify(entry.old_value)}
                </div>
                <div className="rounded bg-emerald-100/60 px-2 py-1 text-emerald-800 dark:bg-emerald-950/40 dark:text-emerald-300 overflow-x-auto">
                  + {JSON.stringify(entry.new_value)}
                </div>
              </div>
            )}
            {entry.kind === 'ADDED' && (
              <div className="rounded bg-emerald-100/60 px-2 py-1 text-emerald-800 dark:bg-emerald-950/40 dark:text-emerald-300 overflow-x-auto">
                + {JSON.stringify(entry.new_value)}
              </div>
            )}
            {entry.kind === 'REMOVED' && (
              <div className="rounded bg-rose-100/60 px-2 py-1 text-rose-800 dark:bg-rose-950/40 dark:text-rose-300 overflow-x-auto">
                - {JSON.stringify(entry.old_value)}
              </div>
            )}
            {entry.kind === 'UNCHANGED' && (
              <div className="text-slate-500 dark:text-slate-400 truncate">
                = {JSON.stringify(entry.new_value)}
              </div>
            )}
          </div>
        );
      })}
    </div>
  );
}

