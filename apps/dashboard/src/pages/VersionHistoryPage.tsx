import { useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { GitCompare, RotateCcw } from 'lucide-react';
import { api } from '@/services/api';
import type { AssignmentTargetType, ConfigRevision, Deployment, DiffEntry, PaginatedResponse } from '@/types/api';
import { Badge, Button, Card, ErrorState, Input, Modal, Select, Skeleton } from '@/components/ui';
import { DiffViewer } from '@/components/DiffViewer';
import { useNotifications } from '@/hooks/useSseEvents';

export function VersionHistoryPage() {
  const qc = useQueryClient();
  const { addToast } = useNotifications();
  const [baseId, setBaseId] = useState('');
  const [targetId, setTargetId] = useState('');
  const [rollbackRev, setRollbackRev] = useState<ConfigRevision | null>(null);
  const [rollbackTargetType, setRollbackTargetType] = useState<AssignmentTargetType>('ALL_DEVICES');
  const [rollbackReason, setRollbackReason] = useState('Rollback to stable baseline');

  const { data, isLoading, error, refetch } = useQuery({
    queryKey: ['revisions'],
    queryFn: () => api.get<PaginatedResponse<ConfigRevision>>('/revisions?page=1&page_size=50'),
  });

  const { data: diffEntries } = useQuery({
    queryKey: ['revisions-diff', baseId, targetId],
    queryFn: () => api.get<DiffEntry[]>(`/revisions/diff?base_id=${baseId}&target_id=${targetId}`),
    enabled: Boolean(baseId && targetId),
  });

  const rollbackMutation = useMutation({
    mutationFn: () => {
      if (!rollbackRev) throw new Error('No revision');
      return api.post<Deployment>(`/revisions/${rollbackRev.id}/rollback`, {
        target_type: rollbackTargetType,
        target_ids: [],
        reason: rollbackReason,
      });
    },
    onSuccess: (dep) => {
      addToast({ title: 'Rollback initiated', description: `Created new revision v${dep.version_number}` });
      setRollbackRev(null);
      qc.invalidateQueries({ queryKey: ['revisions'] });
      qc.invalidateQueries({ queryKey: ['deployments'] });
    },
    onError: (err) => addToast({ title: 'Rollback failed', description: (err as Error).message, variant: 'error' }),
  });

  if (isLoading) return <Skeleton className="h-64" />;
  if (error) return <ErrorState message={(error as Error).message} onRetry={() => refetch()} />;

  return (
    <div className="space-y-6">
      <div>
        <h1 className="text-2xl font-semibold tracking-tight">Configuration Version History &amp; Rollback</h1>
        <p className="text-sm text-slate-500 mt-0.5">
          Immutable configuration revisions with SHA-256 checksums. Rollback always creates a new forward revision.
        </p>
      </div>

      {/* Diff Comparator */}
      <Card className="p-4 space-y-3">
        <div className="flex items-center gap-2 text-base font-semibold">
          <GitCompare className="h-4 w-4" />
          <span>Compare Revisions</span>
        </div>
        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <Select value={baseId} onChange={(e) => setBaseId(e.target.value)}>
            <option value="">Select Base Revision...</option>
            {data?.items.map((r) => (
              <option key={r.id} value={r.id}>v{r.version_number} — {r.change_reason}</option>
            ))}
          </Select>
          <Select value={targetId} onChange={(e) => setTargetId(e.target.value)}>
            <option value="">Select Target Revision...</option>
            {data?.items.map((r) => (
              <option key={r.id} value={r.id}>v{r.version_number} — {r.change_reason}</option>
            ))}
          </Select>
        </div>
        {diffEntries && <DiffViewer entries={diffEntries} />}
      </Card>

      {/* Revision List */}
      <Card className="divide-y divide-slate-100 dark:divide-slate-800">
        {data?.items.map((rev) => (
          <div key={rev.id} className="p-4 flex flex-wrap items-center justify-between gap-3 text-xs">
            <div className="space-y-1">
              <div className="flex items-center gap-2">
                <Badge variant="info">v{rev.version_number}</Badge>
                <span className="font-semibold">{rev.change_reason}</span>
              </div>
              <p className="text-slate-500">
                By {rev.created_by} • {new Date(rev.created_at).toLocaleString()} • Checksum:{' '}
                <span className="font-mono">{rev.checksum.slice(0, 16)}...</span>
              </p>
            </div>
            <Button variant="outline" size="sm" onClick={() => setRollbackRev(rev)}>
              <RotateCcw className="h-3.5 w-3.5" /> Rollback to v{rev.version_number}
            </Button>
          </div>
        ))}
      </Card>

      <Modal
        open={Boolean(rollbackRev)}
        onClose={() => setRollbackRev(null)}
        title={`Rollback to v${rollbackRev?.version_number ?? ''}`}
      >
        <div className="space-y-3 text-xs">
          <p className="text-slate-500">
            This will create a new immutable revision using the snapshot from v{rollbackRev?.version_number} and deploy it to the selected target.
          </p>
          <div>
            <label className="block font-medium mb-1">Target Scope</label>
            <Select className="w-full" value={rollbackTargetType} onChange={(e) => setRollbackTargetType(e.target.value as AssignmentTargetType)}>
              <option value="ALL_DEVICES">All Active Devices</option>
            </Select>
          </div>
          <div>
            <label className="block font-medium mb-1">Rollback Reason</label>
            <Input value={rollbackReason} onChange={(e) => setRollbackReason(e.target.value)} />
          </div>
          <div className="flex justify-end gap-2 pt-2">
            <Button variant="outline" onClick={() => setRollbackRev(null)}>Cancel</Button>
            <Button variant="destructive" disabled={rollbackMutation.isPending} onClick={() => rollbackMutation.mutate()}>
              {rollbackMutation.isPending ? 'Rolling back...' : 'Confirm Rollback'}
            </Button>
          </div>
        </div>
      </Modal>
    </div>
  );
}

