import { useState } from 'react';
import { useQuery } from '@tanstack/react-query';
import { api } from '@/services/api';
import type { Deployment, DeploymentEvent, DeploymentTarget, PaginatedResponse } from '@/types/api';
import { Badge, Button, Card, EmptyState, ErrorState, Modal, Skeleton, statusVariant } from '@/components/ui';

interface DeploymentDetail {
  deployment: Deployment;
  targets: PaginatedResponse<DeploymentTarget>;
  events: DeploymentEvent[];
}

export function DeploymentsPage() {
  const [selectedId, setSelectedId] = useState<string | null>(null);

  const { data, isLoading, error, refetch } = useQuery({
    queryKey: ['deployments'],
    queryFn: () => api.get<PaginatedResponse<Deployment>>('/deployments?page=1&page_size=50'),
    refetchInterval: 5000,
  });

  const { data: detail } = useQuery({
    queryKey: ['deployment-detail', selectedId],
    queryFn: () => api.get<DeploymentDetail>(`/deployments/${selectedId}`),
    enabled: Boolean(selectedId),
    refetchInterval: 5000,
  });

  if (isLoading) return <Skeleton className="h-64" />;
  if (error) return <ErrorState message={(error as Error).message} onRetry={() => refetch()} />;

  return (
    <div className="space-y-4">
      <div>
        <h1 className="text-2xl font-semibold tracking-tight">Status Pengiriman Config</h1>
        <p className="text-sm text-slate-500 mt-0.5">
          APPLIED berarti player mengonfirmasi bahwa JSON sudah diterima dan disimpan. Perubahan perilaku bergantung pada key yang dibaca kode Android.
        </p>
      </div>

      {!data?.items.length ? (
        <EmptyState
          title="No deployments yet"
          description="Create a configuration assignment and click Deploy Now to start a rollout."
        />
      ) : (
        <Card className="overflow-hidden">
          <div className="overflow-x-auto">
            <table className="w-full text-left text-sm">
              <thead className="border-b border-slate-200 bg-slate-50 text-slate-500 dark:border-slate-800 dark:bg-slate-900/60">
                <tr>
                  <th className="p-3">Revision</th>
                  <th className="p-3">Target</th>
                  <th className="p-3">Progress (Applied / Pending / Failed)</th>
                  <th className="p-3">Status</th>
                  <th className="p-3">Reason</th>
                  <th className="p-3 text-right">Details</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-slate-100 dark:divide-slate-800">
                {data.items.map((dep) => (
                  <tr key={dep.id} className="hover:bg-slate-50/70 dark:hover:bg-slate-800/40">
                    <td className="p-3 font-mono font-semibold">v{dep.version_number}</td>
                    <td className="p-3">
                      <Badge>{dep.target_type}</Badge>
                      <span className="ml-1.5 text-slate-500">({dep.total_targets} devices)</span>
                    </td>
                    <td className="p-3 font-mono">
                      <span className="text-emerald-600">{dep.applied_count}</span> /{' '}
                      <span className="text-amber-600">{dep.pending_count}</span> /{' '}
                      <span className="text-rose-600">{dep.failed_count}</span>
                    </td>
                    <td className="p-3">
                      <Badge variant={statusVariant(dep.status)}>{dep.status}</Badge>
                    </td>
                    <td className="p-3 max-w-xs truncate">{dep.change_reason}</td>
                    <td className="p-3 text-right">
                      <Button variant="outline" size="sm" onClick={() => setSelectedId(dep.id)}>
                        Inspect
                      </Button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </Card>
      )}

      <Modal
        open={Boolean(selectedId)}
        onClose={() => setSelectedId(null)}
        title={`Deployment ${detail?.deployment.id ?? ''}`}
        maxWidth="max-w-3xl"
      >
        {detail && (
          <div className="space-y-4 text-xs">
            <div>
              <h3 className="font-semibold mb-2">Per-Device Targets</h3>
              <div className="overflow-x-auto rounded border border-slate-200 dark:border-slate-800">
                <table className="w-full text-left">
                  <thead className="bg-slate-50 dark:bg-slate-950 text-slate-500">
                    <tr>
                      <th className="p-2">Device ID</th>
                      <th className="p-2">Status</th>
                      <th className="p-2">Correlation ID</th>
                      <th className="p-2">Error</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-slate-100 dark:divide-slate-800">
                    {detail.targets.items.map((t) => (
                      <tr key={t.id}>
                        <td className="p-2 font-mono">{t.device_id}</td>
                        <td className="p-2"><Badge variant={statusVariant(t.status)}>{t.status}</Badge></td>
                        <td className="p-2 font-mono text-[11px] text-slate-400">{t.correlation_id}</td>
                        <td className="p-2 text-rose-600">{t.last_error || '—'}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </div>

            <div>
              <h3 className="font-semibold mb-2">Event Timeline</h3>
              <div className="space-y-1.5">
                {detail.events.map((ev) => (
                  <div key={ev.id} className="flex items-center justify-between rounded border border-slate-100 p-2 dark:border-slate-800">
                    <div>
                      <span className="font-mono font-medium">{ev.device_id}</span> • {ev.message}
                    </div>
                    <div className="flex items-center gap-2">
                      {ev.simulated && <Badge variant="sim">SIM</Badge>}
                      <Badge variant={statusVariant(ev.status)}>{ev.status}</Badge>
                    </div>
                  </div>
                ))}
              </div>
            </div>
          </div>
        )}
      </Modal>
    </div>
  );
}

