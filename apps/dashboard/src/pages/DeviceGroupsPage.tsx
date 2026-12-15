import { useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Plus, Trash2 } from 'lucide-react';
import { api } from '@/services/api';
import type { Device, DeviceGroup, GroupType, PaginatedResponse } from '@/types/api';
import { Badge, Button, Card, ErrorState, Input, Modal, Select, Skeleton } from '@/components/ui';
import { ConfirmDialog } from '@/components/ConfirmDialog';
import { useNotifications } from '@/hooks/useSseEvents';

export function DeviceGroupsPage() {
  const qc = useQueryClient();
  const { addToast } = useNotifications();
  const [createOpen, setCreateOpen] = useState(false);
  const [deleteTarget, setDeleteTarget] = useState<DeviceGroup | null>(null);
  const [form, setForm] = useState<{ name: string; description: string; group_type: GroupType; member_device_ids: string[] }>({
    name: '',
    description: '',
    group_type: 'CUSTOMER',
    member_device_ids: [],
  });

  const { data, isLoading, error, refetch } = useQuery({
    queryKey: ['device-groups'],
    queryFn: () => api.get<PaginatedResponse<DeviceGroup>>('/device-groups?page=1&page_size=100'),
  });

  const { data: devices } = useQuery({
    queryKey: ['devices', 'all-short'],
    queryFn: () => api.get<PaginatedResponse<Device>>('/devices?page=1&page_size=200'),
  });

  const createMutation = useMutation({
    mutationFn: () => api.post<DeviceGroup>('/device-groups', form),
    onSuccess: (g) => {
      addToast({ title: 'Group created', description: g.name });
      setCreateOpen(false);
      setForm({ name: '', description: '', group_type: 'CUSTOMER', member_device_ids: [] });
      qc.invalidateQueries({ queryKey: ['device-groups'] });
      qc.invalidateQueries({ queryKey: ['overview'] });
    },
    onError: (err) => addToast({ title: 'Error', description: (err as Error).message, variant: 'error' }),
  });

  const deleteMutation = useMutation({
    mutationFn: (id: string) => api.delete(`/device-groups/${id}`),
    onSuccess: () => {
      addToast({ title: 'Group deleted' });
      setDeleteTarget(null);
      qc.invalidateQueries({ queryKey: ['device-groups'] });
    },
    onError: (err) => {
      addToast({ title: 'Cannot delete group', description: (err as Error).message, variant: 'error' });
      setDeleteTarget(null);
    },
  });

  const toggleMember = (devId: string) => {
    setForm((prev) => ({
      ...prev,
      member_device_ids: prev.member_device_ids.includes(devId)
        ? prev.member_device_ids.filter((id) => id !== devId)
        : [...prev.member_device_ids, devId],
    }));
  };

  if (isLoading) return <Skeleton className="h-64" />;
  if (error) return <ErrorState message={(error as Error).message} onRetry={() => refetch()} />;

  return (
    <div className="space-y-4">
      <div className="flex items-center justify-between">
        <div>
          <h1 className="text-2xl font-semibold tracking-tight">Device Groups</h1>
          <p className="text-sm text-slate-500 mt-0.5">Organize devices by Customer, Location, Region, Environment, or Model.</p>
        </div>
        <Button size="sm" onClick={() => setCreateOpen(true)}>
          <Plus className="h-4 w-4" /> Create Group
        </Button>
      </div>

      <div className="grid grid-cols-1 gap-4 md:grid-cols-2 lg:grid-cols-3">
        {data?.items.map((grp) => (
          <Card key={grp.id} className="p-4 flex flex-col justify-between">
            <div>
              <div className="flex items-start justify-between gap-2">
                <div>
                  <h2 className="text-base font-semibold">{grp.name}</h2>
                  <Badge variant="info" className="mt-1">{grp.group_type}</Badge>
                </div>
                <Button variant="ghost" size="sm" onClick={() => setDeleteTarget(grp)} title="Delete group">
                  <Trash2 className="h-4 w-4 text-rose-500" />
                </Button>
              </div>
              <p className="mt-2 text-xs text-slate-500">{grp.description}</p>
            </div>
            <div className="mt-4 pt-3 border-t border-slate-100 dark:border-slate-800 flex items-center justify-between text-xs">
              <span className="font-medium">{grp.member_device_ids.length} devices</span>
              <span className="font-mono text-[11px] text-slate-400">{grp.id}</span>
            </div>
          </Card>
        ))}
      </div>

      <Modal open={createOpen} onClose={() => setCreateOpen(false)} title="Create Device Group">
        <form
          onSubmit={(e) => {
            e.preventDefault();
            createMutation.mutate();
          }}
          className="space-y-3"
        >
          <div>
            <label className="block text-xs font-medium mb-1">Group Name</label>
            <Input required value={form.name} onChange={(e) => setForm({ ...form, name: e.target.value })} placeholder="Retail West Java" />
          </div>
          <div>
            <label className="block text-xs font-medium mb-1">Group Type</label>
            <Select className="w-full" value={form.group_type} onChange={(e) => setForm({ ...form, group_type: e.target.value as GroupType })}>
              <option value="CUSTOMER">Customer</option>
              <option value="COMPANY">Company</option>
              <option value="LOCATION">Location</option>
              <option value="REGION">Region</option>
              <option value="DEVICE_MODEL">Device Model</option>
              <option value="APPLICATION_VERSION">Application Version</option>
              <option value="ENVIRONMENT">Environment</option>
              <option value="CUSTOM">Custom</option>
            </Select>
          </div>
          <div>
            <label className="block text-xs font-medium mb-1">Description</label>
            <Input required value={form.description} onChange={(e) => setForm({ ...form, description: e.target.value })} />
          </div>
          <div>
            <label className="block text-xs font-medium mb-1">Initial Members ({form.member_device_ids.length} selected)</label>
            <div className="max-h-40 overflow-y-auto rounded border border-slate-200 p-2 space-y-1 dark:border-slate-800">
              {devices?.items.map((d) => (
                <label key={d.device_id} className="flex items-center gap-2 text-xs cursor-pointer">
                  <input
                    type="checkbox"
                    checked={form.member_device_ids.includes(d.device_id)}
                    onChange={() => toggleMember(d.device_id)}
                  />
                  <span>{d.name}</span>
                  <span className="font-mono text-slate-400">({d.device_id})</span>
                </label>
              ))}
            </div>
          </div>
          <div className="flex justify-end gap-2 pt-2">
            <Button type="button" variant="outline" onClick={() => setCreateOpen(false)}>Cancel</Button>
            <Button type="submit" disabled={createMutation.isPending}>Create</Button>
          </div>
        </form>
      </Modal>

      <ConfirmDialog
        open={Boolean(deleteTarget)}
        onClose={() => setDeleteTarget(null)}
        onConfirm={() => deleteTarget && deleteMutation.mutate(deleteTarget.id)}
        title="Delete Device Group"
        description={`Are you sure you want to delete '${deleteTarget?.name}'? Groups referenced by active assignments cannot be deleted.`}
        confirmLabel="Delete Group"
        destructive
        loading={deleteMutation.isPending}
      />
    </div>
  );
}

