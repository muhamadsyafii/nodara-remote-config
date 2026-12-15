import { useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { ExternalLink, Plus } from 'lucide-react';
import { api } from '@/services/api';
import type { PaginatedResponse, RoleName, SystemHealth, SystemSetting, UserPublic } from '@/types/api';
import { Badge, Button, Card, ErrorState, Input, Modal, Select, Skeleton, statusVariant } from '@/components/ui';
import { useNotifications } from '@/hooks/useSseEvents';

export function UsersPage() {
  const qc = useQueryClient();
  const { addToast } = useNotifications();
  const [open, setOpen] = useState(false);
  const [form, setForm] = useState({ email: '', display_name: '', password: '', role: 'OPERATOR' as RoleName });

  const { data, isLoading, error, refetch } = useQuery({
    queryKey: ['users'],
    queryFn: () => api.get<PaginatedResponse<UserPublic>>('/users?page=1&page_size=50'),
  });

  const createMutation = useMutation({
    mutationFn: () => api.post<UserPublic>('/users', form),
    onSuccess: (u) => {
      addToast({ title: 'User created', description: u.email });
      setOpen(false);
      setForm({ email: '', display_name: '', password: '', role: 'OPERATOR' });
      qc.invalidateQueries({ queryKey: ['users'] });
    },
    onError: (err) => addToast({ title: 'Error', description: (err as Error).message, variant: 'error' }),
  });

  if (isLoading) return <Skeleton className="h-64" />;
  if (error) return <ErrorState message={(error as Error).message} onRetry={() => refetch()} />;

  return (
    <div className="space-y-4">
      <div className="flex items-center justify-between">
        <div>
          <h1 className="text-2xl font-semibold tracking-tight">User Management</h1>
          <p className="text-sm text-slate-500 mt-0.5">Manage administrator accounts and RBAC role assignments.</p>
        </div>
        <Button size="sm" onClick={() => setOpen(true)}><Plus className="h-4 w-4" /> Add User</Button>
      </div>

      <Card className="overflow-hidden">
        <table className="w-full text-left text-sm">
          <thead className="border-b border-slate-200 bg-slate-50 text-slate-500 dark:border-slate-800 dark:bg-slate-900/60">
            <tr>
              <th className="p-3">Display Name</th>
              <th className="p-3">Email</th>
              <th className="p-3">Role</th>
              <th className="p-3">Status</th>
            </tr>
          </thead>
          <tbody className="divide-y divide-slate-100 dark:divide-slate-800">
            {data?.items.map((u) => (
              <tr key={u.id}>
                <td className="p-3 font-medium">{u.display_name}</td>
                <td className="p-3 font-mono">{u.email}</td>
                <td className="p-3"><Badge variant="info">{u.role}</Badge></td>
                <td className="p-3"><Badge variant={u.is_active ? 'success' : 'danger'}>{u.is_active ? 'ACTIVE' : 'INACTIVE'}</Badge></td>
              </tr>
            ))}
          </tbody>
        </table>
      </Card>

      <Modal open={open} onClose={() => setOpen(false)} title="Create User">
        <form onSubmit={(e) => { e.preventDefault(); createMutation.mutate(); }} className="space-y-3">
          <div>
            <label className="block text-xs font-medium mb-1">Display Name</label>
            <Input required value={form.display_name} onChange={(e) => setForm({ ...form, display_name: e.target.value })} />
          </div>
          <div>
            <label className="block text-xs font-medium mb-1">Email</label>
            <Input type="email" required value={form.email} onChange={(e) => setForm({ ...form, email: e.target.value })} />
          </div>
          <div>
            <label className="block text-xs font-medium mb-1">Password (min 8 chars)</label>
            <Input type="password" required minLength={8} value={form.password} onChange={(e) => setForm({ ...form, password: e.target.value })} />
          </div>
          <div>
            <label className="block text-xs font-medium mb-1">Role</label>
            <Select className="w-full" value={form.role} onChange={(e) => setForm({ ...form, role: e.target.value as RoleName })}>
              <option value="ADMIN">ADMIN</option>
              <option value="OPERATOR">OPERATOR</option>
              <option value="VIEWER">VIEWER</option>
            </Select>
          </div>
          <div className="flex justify-end gap-2 pt-2">
            <Button type="button" variant="outline" onClick={() => setOpen(false)}>Cancel</Button>
            <Button type="submit" disabled={createMutation.isPending}>Create</Button>
          </div>
        </form>
      </Modal>
    </div>
  );
}

export function RolesPage() {
  const { data, isLoading, error, refetch } = useQuery({
    queryKey: ['roles'],
    queryFn: () => api.get<{ name: string; description: string; permissions: string[] }[]>('/roles'),
  });

  if (isLoading) return <Skeleton className="h-64" />;
  if (error) return <ErrorState message={(error as Error).message} onRetry={() => refetch()} />;

  return (
    <div className="space-y-4">
      <div>
        <h1 className="text-2xl font-semibold tracking-tight">Roles &amp; Permissions</h1>
        <p className="text-sm text-slate-500 mt-0.5">Operation-based RBAC enforced on every backend REST endpoint.</p>
      </div>
      <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
        {data?.map((role) => (
          <Card key={role.name} className="p-4 space-y-2">
            <h2 className="text-base font-semibold">{role.name}</h2>
            <p className="text-sm text-slate-500 mt-0.5">{role.description}</p>
            <div className="flex flex-wrap gap-1.5 pt-2">
              {role.permissions.map((p) => (
                <Badge key={p} variant="neutral">{p}</Badge>
              ))}
            </div>
          </Card>
        ))}
      </div>
    </div>
  );
}

export function SettingsPage() {
  const { data, isLoading, error, refetch } = useQuery({
    queryKey: ['settings'],
    queryFn: () => api.get<SystemSetting[]>('/settings'),
  });

  if (isLoading) return <Skeleton className="h-48" />;
  if (error) return <ErrorState message={(error as Error).message} onRetry={() => refetch()} />;

  return (
    <div className="space-y-4">
      <div>
        <h1 className="text-2xl font-semibold tracking-tight">Platform Settings</h1>
        <p className="text-sm text-slate-500 mt-0.5">System-wide deployment timeouts and heartbeat policies.</p>
      </div>
      <Card className="divide-y divide-slate-100 dark:divide-slate-800">
        {data?.map((s) => (
          <div key={s.key} className="p-4 flex items-center justify-between text-xs">
            <div>
              <p className="font-mono font-semibold">{s.key}</p>
              <p className="text-slate-500 mt-0.5">{s.description}</p>
            </div>
            <Badge variant="info">{JSON.stringify(s.value)}</Badge>
          </div>
        ))}
      </Card>
    </div>
  );
}

export function SystemHealthPage() {
  const { data, isLoading, error, refetch } = useQuery({
    queryKey: ['system-health'],
    queryFn: () => api.get<SystemHealth>('/system/health'),
  });

  if (isLoading) return <Skeleton className="h-48" />;
  if (error || !data) return <ErrorState message={(error as Error)?.message || 'Health check failed'} onRetry={() => refetch()} />;

  return (
    <div className="space-y-4">
      <div className="flex items-center justify-between">
        <div>
          <h1 className="text-2xl font-semibold tracking-tight">System Health &amp; API Diagnostics</h1>
          <p className="text-sm text-slate-500 mt-0.5">Runtime mode, database status, and MQTT transport readiness.</p>
        </div>
        <a
          href="/docs"
          target="_blank"
          rel="noreferrer"
          className="inline-flex items-center gap-1.5 rounded-md border border-slate-300 px-3 py-1.5 text-xs font-medium hover:bg-slate-50 dark:border-slate-700 dark:hover:bg-slate-800"
        >
          OpenAPI / Swagger Docs <ExternalLink className="h-3.5 w-3.5" />
        </a>
      </div>

      <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-3">
        <Card className="p-4">
          <span className="text-xs text-slate-500">Server Status</span>
          <p className="mt-1"><Badge variant={statusVariant(data.status)}>{data.status}</Badge></p>
        </Card>
        <Card className="p-4">
          <span className="text-xs text-slate-500">Application Mode</span>
          <p className="mt-1 font-mono text-base font-semibold uppercase">{data.app_mode} ({data.app_env})</p>
        </Card>
        <Card className="p-4">
          <span className="text-xs text-slate-500">Database Backend</span>
          <p className="mt-1 font-mono text-base font-semibold">{data.database_status}</p>
        </Card>
        <Card className="p-4">
          <span className="text-xs text-slate-500">MQTT Transport</span>
          <p className="mt-1"><Badge variant={statusVariant(data.mqtt_status)}>{data.mqtt_status}</Badge></p>
          <p className="mt-1.5 font-mono text-[11px] text-slate-500">
            {data.mqtt_enabled
              ? `${data.mqtt_host || '(no host)'}:${data.mqtt_port}`
              : 'MQTT_ENABLED=false'}
          </p>
        </Card>
        <Card className="p-4">
          <span className="text-xs text-slate-500">Mock Auth</span>
          <p className="mt-1 font-mono text-sm">{data.mock_auth_enabled ? 'ENABLED (Dev Only)' : 'DISABLED'}</p>
        </Card>
        <Card className="p-4">
          <span className="text-xs text-slate-500">Server Timestamp</span>
          <p className="mt-1 font-mono text-xs">{new Date(data.timestamp).toLocaleString()}</p>
        </Card>
      </div>
    </div>
  );
}

