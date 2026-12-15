import { useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Plus } from 'lucide-react';
import { api } from '@/services/api';
import type { ApplicationVersion, PaginatedResponse } from '@/types/api';
import { Badge, Button, Card, ErrorState, Input, Modal, Skeleton, statusVariant } from '@/components/ui';
import { useNotifications } from '@/hooks/useSseEvents';

export function AppUpdatesPage() {
  const qc = useQueryClient();
  const { addToast } = useNotifications();
  const [open, setOpen] = useState(false);
  const [form, setForm] = useState({
    app_name: 'Android Player',
    version_name: '1.4.8',
    version_code: 7,
    download_url: 'https://portal.example.com/releases/Player-1.4.8.apk',
    apk_checksum: 'sha256:00000000000000000000000000000000',
    release_notes: '',
    target_android_version: 'Android 11+',
    release_channel: 'staging',
  });

  const { data, isLoading, error, refetch } = useQuery({
    queryKey: ['app-versions'],
    queryFn: () => api.get<PaginatedResponse<ApplicationVersion>>('/application-versions?page=1&page_size=50'),
  });

  const createMutation = useMutation({
    mutationFn: () => api.post<ApplicationVersion>('/application-versions', form),
    onSuccess: (v) => {
      addToast({ title: 'Application version registered', description: `v${v.version_name}` });
      setOpen(false);
      qc.invalidateQueries({ queryKey: ['app-versions'] });
    },
    onError: (err) => addToast({ title: 'Error', description: (err as Error).message, variant: 'error' }),
  });

  if (isLoading) return <Skeleton className="h-64" />;
  if (error) return <ErrorState message={(error as Error).message} onRetry={() => refetch()} />;

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <div className="flex items-center gap-2">
            <h1 className="text-2xl font-semibold tracking-tight">Application Updates</h1>
            <Badge variant="sim">Metadata &amp; Simulation Only</Badge>
          </div>
          <p className="text-sm text-slate-500 mt-0.5">
            Manage Android Player APK metadata and release channels. No live APK downloads are executed in Mock Mode.
          </p>
        </div>
        <Button size="sm" onClick={() => setOpen(true)}>
          <Plus className="h-4 w-4" /> Register Version
        </Button>
      </div>

      <Card className="overflow-hidden">
        <div className="overflow-x-auto">
          <table className="w-full text-left text-sm">
            <thead className="border-b border-slate-200 bg-slate-50 text-slate-500 dark:border-slate-800 dark:bg-slate-900/60">
              <tr>
                <th className="p-3">Application</th>
                <th className="p-3">Version</th>
                <th className="p-3">Channel</th>
                <th className="p-3">Target OS</th>
                <th className="p-3">Checksum</th>
                <th className="p-3">Status</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-100 dark:divide-slate-800">
              {data?.items.map((v) => (
                <tr key={v.id}>
                  <td className="p-3 font-medium">{v.app_name}</td>
                  <td className="p-3 font-mono">v{v.version_name} ({v.version_code})</td>
                  <td className="p-3"><Badge variant="info">{v.release_channel}</Badge></td>
                  <td className="p-3">{v.target_android_version}</td>
                  <td className="p-3 font-mono text-[11px] max-w-xs truncate">{v.apk_checksum}</td>
                  <td className="p-3"><Badge variant={statusVariant(v.deployment_status)}>{v.deployment_status}</Badge></td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </Card>

      <Modal open={open} onClose={() => setOpen(false)} title="Register Application Version">
        <form
          onSubmit={(e) => {
            e.preventDefault();
            createMutation.mutate();
          }}
          className="space-y-3"
        >
          <div className="grid grid-cols-2 gap-3">
            <div>
              <label className="block text-xs font-medium mb-1">Version Name</label>
              <Input required value={form.version_name} onChange={(e) => setForm({ ...form, version_name: e.target.value })} />
            </div>
            <div>
              <label className="block text-xs font-medium mb-1">Version Code</label>
              <Input type="number" required value={form.version_code} onChange={(e) => setForm({ ...form, version_code: Number(e.target.value) })} />
            </div>
          </div>
          <div>
            <label className="block text-xs font-medium mb-1">Download URL</label>
            <Input required value={form.download_url} onChange={(e) => setForm({ ...form, download_url: e.target.value })} />
          </div>
          <div>
            <label className="block text-xs font-medium mb-1">Release Notes</label>
            <Input required value={form.release_notes} onChange={(e) => setForm({ ...form, release_notes: e.target.value })} />
          </div>
          <div className="flex justify-end gap-2 pt-2">
            <Button type="button" variant="outline" onClick={() => setOpen(false)}>Cancel</Button>
            <Button type="submit" disabled={createMutation.isPending}>Save Metadata</Button>
          </div>
        </form>
      </Modal>
    </div>
  );
}

