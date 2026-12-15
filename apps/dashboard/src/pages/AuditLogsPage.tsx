import { useState } from 'react';
import { useQuery } from '@tanstack/react-query';
import { api } from '@/services/api';
import type { AuditLog, PaginatedResponse } from '@/types/api';
import { Badge, Card, ErrorState, Input, PaginationBar, Skeleton } from '@/components/ui';

export function AuditLogsPage() {
  const [page, setPage] = useState(1);
  const [search, setSearch] = useState('');

  const { data, isLoading, error, refetch } = useQuery({
    queryKey: ['audit-logs', page, search],
    queryFn: () =>
      api.get<PaginatedResponse<AuditLog>>(
        `/audit-logs?page=${page}&page_size=25${search ? `&search=${encodeURIComponent(search)}` : ''}`
      ),
  });

  if (isLoading) return <Skeleton className="h-64" />;
  if (error) return <ErrorState message={(error as Error).message} onRetry={() => refetch()} />;

  return (
    <div className="space-y-4">
      <div>
        <h1 className="text-2xl font-semibold tracking-tight">Administrator Audit Logs</h1>
        <p className="text-sm text-slate-500 mt-0.5">Immutable record of configuration, deployment, and security actions.</p>
      </div>

      <Card className="p-3">
        <Input
          placeholder="Search action, actor email, or resource ID..."
          value={search}
          onChange={(e) => {
            setSearch(e.target.value);
            setPage(1);
          }}
        />
      </Card>

      <Card className="overflow-hidden">
        <div className="overflow-x-auto">
          <table className="w-full text-left text-sm">
            <thead className="border-b border-slate-200 bg-slate-50 text-slate-500 dark:border-slate-800 dark:bg-slate-900/60">
              <tr>
                <th className="p-3">Timestamp</th>
                <th className="p-3">Actor</th>
                <th className="p-3">Action</th>
                <th className="p-3">Resource</th>
                <th className="p-3">Details</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-100 dark:divide-slate-800">
              {data?.items.map((log) => (
                <tr key={log.id}>
                  <td className="p-3 whitespace-nowrap text-slate-500">{new Date(log.created_at).toLocaleString()}</td>
                  <td className="p-3">
                    <div className="font-medium">{log.actor_email}</div>
                    <div className="text-[11px] text-slate-400">{log.actor_role}</div>
                  </td>
                  <td className="p-3 font-mono font-semibold">
                    {log.action} {log.simulated && <Badge variant="sim" className="ml-1">SIM</Badge>}
                  </td>
                  <td className="p-3 font-mono">{log.resource_type}:{log.resource_id}</td>
                  <td className="p-3 font-mono text-[11px] max-w-md truncate">{JSON.stringify(log.details)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
        {data && (
          <PaginationBar page={data.page} totalPages={data.total_pages} total={data.total} onPageChange={setPage} />
        )}
      </Card>
    </div>
  );
}

