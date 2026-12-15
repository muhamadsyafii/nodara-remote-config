import { useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Copy, Plus, Upload } from 'lucide-react';
import { api } from '@/services/api';
import type { ConfigProfile, PaginatedResponse } from '@/types/api';
import { Badge, Button, Card, ErrorState, Input, Modal, Skeleton, statusVariant } from '@/components/ui';
import { JsonEditor } from '@/components/JsonEditor';
import { useNotifications } from '@/hooks/useSseEvents';

function profilePreview(values: Record<string, unknown>) {
  return Object.fromEntries(Object.entries(values).map(([key, value]) => [
    key,
    typeof value === 'string' && (value.startsWith('[NODARA_ENC_V1:') || value.startsWith('[PROTECTED_CREDENTIAL_REF:'))
      ? '[TERSIMPAN SEBAGAI RAHASIA]'
      : value,
  ]));
}

export function ProfilesPage() {
  const qc = useQueryClient();
  const { addToast } = useNotifications();
  const [createOpen, setCreateOpen] = useState(false);
  const [selected, setSelected] = useState<ConfigProfile | null>(null);
  const [editValues, setEditValues] = useState<Record<string, unknown>>({});
  const [jsonValid, setJsonValid] = useState(true);
  const [form, setForm] = useState({ name: '', description: '' });

  const { data, isLoading, error, refetch } = useQuery({
    queryKey: ['profiles'],
    queryFn: () => api.get<PaginatedResponse<ConfigProfile>>('/configuration-profiles?page=1&page_size=50'),
  });

  const createMutation = useMutation({
    mutationFn: () =>
      api.post<ConfigProfile>('/configuration-profiles', {
        name: form.name,
        description: form.description,
        values: {},
      }),
    onSuccess: (p) => {
      addToast({ title: 'Profile created', description: p.name });
      setCreateOpen(false);
      setForm({ name: '', description: '' });
      qc.invalidateQueries({ queryKey: ['profiles'] });
    },
    onError: (err) => addToast({ title: 'Error', description: (err as Error).message, variant: 'error' }),
  });

  const saveDraftMutation = useMutation({
    mutationFn: () => {
      if (!selected) throw new Error('No profile');
      return api.put(`/configuration-profiles/${selected.id}`, { values: editValues });
    },
    onSuccess: () => {
      addToast({ title: 'Draft profile saved' });
      setSelected(null);
      qc.invalidateQueries({ queryKey: ['profiles'] });
    },
    onError: (err) => addToast({ title: 'Cannot update', description: (err as Error).message, variant: 'error' }),
  });

  const publishMutation = useMutation({
    mutationFn: (id: string) => api.post(`/configuration-profiles/${id}/publish`, { change_reason: 'Published from dashboard' }),
    onSuccess: () => {
      addToast({ title: 'Profile published', description: 'Immutable revision created' });
      qc.invalidateQueries({ queryKey: ['profiles'] });
      qc.invalidateQueries({ queryKey: ['revisions'] });
    },
    onError: (err) => addToast({ title: 'Publish failed', description: (err as Error).message, variant: 'error' }),
  });

  const duplicateMutation = useMutation({
    mutationFn: (id: string) => api.post(`/configuration-profiles/${id}/duplicate`),
    onSuccess: () => {
      addToast({ title: 'Profile duplicated as Draft' });
      qc.invalidateQueries({ queryKey: ['profiles'] });
    },
  });

  if (isLoading) return <Skeleton className="h-64" />;
  if (error) return <ErrorState message={(error as Error).message} onRetry={() => refetch()} />;

  return (
    <div className="space-y-4">
      <div className="flex items-center justify-between">
        <div>
          <h1 className="text-2xl font-semibold tracking-tight">Configuration Profiles</h1>
          <p className="text-sm text-slate-500 mt-0.5">Reusable configuration templates. Published revisions are immutable.</p>
        </div>
        <Button size="sm" onClick={() => setCreateOpen(true)}>
          <Plus className="h-4 w-4" /> New Profile
        </Button>
      </div>

      <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
        {data?.items.map((prof) => (
          <Card key={prof.id} className="p-4 space-y-3">
            <div className="flex items-start justify-between gap-2">
              <div>
                <div className="flex items-center gap-2">
                  <h2 className="text-base font-semibold">{prof.name}</h2>
                  <Badge variant={statusVariant(prof.status)}>{prof.status}</Badge>
                </div>
                <p className="mt-1 text-sm text-slate-500">{prof.description}</p>
              </div>
              <span className="font-mono text-xs text-slate-400">rev {prof.current_revision}</span>
            </div>

            <div className="rounded bg-slate-50 p-2.5 text-xs font-mono max-h-28 overflow-y-auto dark:bg-slate-950">
              {JSON.stringify(profilePreview(prof.values), null, 2)}
            </div>

            <div className="flex flex-wrap gap-2 pt-1">
              <Button
                variant="outline"
                size="sm"
                onClick={() => {
                  setSelected(prof);
                  setEditValues(prof.values);
                }}
              >
                {prof.status === 'PUBLISHED' ? 'View JSON' : 'Edit Draft'}
              </Button>
              {prof.status === 'DRAFT' && (
                <Button size="sm" onClick={() => publishMutation.mutate(prof.id)}>
                  <Upload className="h-3.5 w-3.5" /> Publish
                </Button>
              )}
              <Button variant="ghost" size="sm" onClick={() => duplicateMutation.mutate(prof.id)}>
                <Copy className="h-3.5 w-3.5" /> Duplicate
              </Button>
            </div>
          </Card>
        ))}
      </div>

      <Modal open={createOpen} onClose={() => setCreateOpen(false)} title="Create Configuration Profile">
        <form
          onSubmit={(e) => {
            e.preventDefault();
            createMutation.mutate();
          }}
          className="space-y-3"
        >
          <div>
            <label className="block text-xs font-medium mb-1">Profile Name</label>
            <Input required value={form.name} onChange={(e) => setForm({ ...form, name: e.target.value })} placeholder="Customer Retail C" />
          </div>
          <div>
            <label className="block text-xs font-medium mb-1">Description</label>
            <Input required value={form.description} onChange={(e) => setForm({ ...form, description: e.target.value })} />
          </div>
          <div className="flex justify-end gap-2 pt-2">
            <Button type="button" variant="outline" onClick={() => setCreateOpen(false)}>Cancel</Button>
            <Button type="submit" disabled={createMutation.isPending}>Create Draft</Button>
          </div>
        </form>
      </Modal>

      <Modal
        open={Boolean(selected)}
        onClose={() => setSelected(null)}
        title={selected ? `${selected.name} (${selected.status})` : ''}
        maxWidth="max-w-2xl"
      >
        {selected && (
          <div className="space-y-4">
            <p className="text-sm text-slate-500">
              Nilai rahasia tersimpan sebagai teks terenkripsi. Biarkan nilainya untuk mempertahankan rahasia lama,
              atau ganti dengan nilai baru untuk memperbaruinya.
            </p>
            <JsonEditor
              value={editValues}
              readOnly={selected.status === 'PUBLISHED'}
              rows={12}
              onChange={(parsed, valid) => {
                setJsonValid(valid);
                if (valid && parsed && typeof parsed === 'object') {
                  setEditValues(parsed as Record<string, unknown>);
                }
              }}
            />
            <div className="flex justify-end gap-2">
              <Button variant="outline" onClick={() => setSelected(null)}>Close</Button>
              {selected.status === 'DRAFT' && (
                <Button disabled={!jsonValid || saveDraftMutation.isPending} onClick={() => saveDraftMutation.mutate()}>
                  Save Draft
                </Button>
              )}
            </div>
          </div>
        )}
      </Modal>
    </div>
  );
}

