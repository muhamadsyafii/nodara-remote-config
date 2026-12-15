import { useState } from 'react';
import { Link, useParams } from 'react-router-dom';
import { useQuery } from '@tanstack/react-query';
import { ArrowLeft } from 'lucide-react';
import { api } from '@/services/api';
import type { Device, DeviceActivityEntry } from '@/types/api';
import { Badge, Card, CopyButton, ErrorState, Skeleton, statusVariant } from '@/components/ui';

interface DeviceDetailData {
  device: Device;
  desired_config?: { version_number: number; checksum: string; config_snapshot: Record<string, unknown>; updated_at: string } | null;
  reported_config?: { version_number: number; checksum: string; config_snapshot: Record<string, unknown>; status: string; last_error?: string | null; reported_at: string } | null;
  effective_config: { key: string; value: unknown; source: string; source_name: string; priority: number }[];
  activities: DeviceActivityEntry[];
}

const TABS = ['Overview', 'Configuration', 'Deployment History', 'Application Info', 'Connection History', 'Activity Logs'] as const;

export function DeviceDetailPage() {
  const { id } = useParams<{ id: string }>();
  const [tab, setTab] = useState<(typeof TABS)[number]>('Overview');

  const { data, isLoading, error, refetch } = useQuery({
    queryKey: ['device-detail', id],
    queryFn: () => api.get<DeviceDetailData>(`/devices/${id}`),
    enabled: Boolean(id),
    refetchInterval: 5000,
  });

  if (isLoading) return <Skeleton className="h-96" />;
  if (error || !data) return <ErrorState message={(error as Error)?.message || 'Device not found'} onRetry={() => refetch()} />;

  const { device, desired_config, reported_config, effective_config, activities } = data;

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-3">
          <Link to="/devices" className="rounded p-1.5 hover:bg-slate-100 dark:hover:bg-slate-800">
            <ArrowLeft className="h-4 w-4" />
          </Link>
          <div>
            <div className="flex items-center gap-2">
              <h1 className="text-2xl font-semibold tracking-tight">{device.name}</h1>
              <Badge variant={statusVariant(device.connection_status)}>{device.connection_status}</Badge>
              <Badge variant={statusVariant(device.sync_status)}>{device.sync_status}</Badge>
              {device.is_simulated && <Badge variant="sim">SIMULATED</Badge>}
            </div>
            <div className="flex items-center gap-1 text-xs text-slate-500 font-mono">
              <span>{device.device_id}</span>
              <CopyButton text={device.device_id} />
            </div>
          </div>
        </div>
      </div>

      <Card className="p-4">
        <div className="flex flex-wrap items-center gap-2">
          <h2 className="font-semibold">Koneksi MQTT player</h2>
          <Badge variant={statusVariant(device.connection_status)}>{device.connection_status}</Badge>
        </div>
        <p className="mt-2 text-sm text-slate-600 dark:text-slate-300">
          {device.connection_status === 'ONLINE'
            ? 'Player mengirim status ONLINE melalui broker MQTT.'
            : device.connection_status === 'OFFLINE'
              ? 'Player mengirim status OFFLINE atau broker menjalankan Last Will.'
              : 'Belum ada pesan status dari player. Pastikan Device ID ini sama dengan username MQTT di Android dan pengaturan broker TLS sudah disimpan.'}
        </p>
        <p className="mt-1 text-xs text-slate-500">
          Terakhir terlihat: {device.last_seen_at ? new Date(device.last_seen_at).toLocaleString() : 'Belum pernah'}
        </p>
      </Card>

      {/* Tabs */}
      <div className="flex flex-wrap gap-1 border-b border-slate-200 dark:border-slate-800">
        {TABS.map((t) => (
          <button
            key={t}
            type="button"
            onClick={() => setTab(t)}
            className={`px-3 py-2 text-xs font-medium border-b-2 transition-colors cursor-pointer ${
              tab === t
                ? 'border-sky-600 text-sky-600 dark:text-sky-400'
                : 'border-transparent text-slate-500 hover:text-slate-900 dark:hover:text-slate-200'
            }`}
          >
            {t}
          </button>
        ))}
      </div>

      {tab === 'Overview' && (
        <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
          <Card className="p-4 space-y-2 text-xs">
            <h2 className="text-base font-semibold mb-2">Hardware &amp; Identity</h2>
            <div className="grid grid-cols-2 gap-2">
              <span className="text-slate-500">Model:</span><span>{device.model}</span>
              <span className="text-slate-500">Manufacturer:</span><span>{device.manufacturer}</span>
              <span className="text-slate-500">Android Version:</span><span>{device.android_version}</span>
              <span className="text-slate-500">Location:</span><span>{device.location}</span>
              <span className="text-slate-500">IP Address:</span><span className="font-mono">{device.ip_address || '—'}</span>
              <span className="text-slate-500">Tags:</span><span>{device.tags.join(', ') || '—'}</span>
            </div>
          </Card>

          <Card className="p-4 space-y-2 text-xs">
            <h2 className="text-base font-semibold mb-2">Configuration State</h2>
            <div className="grid grid-cols-2 gap-2">
              <span className="text-slate-500">Desired Version:</span><span className="font-mono">v{device.desired_version}</span>
              <span className="text-slate-500">Reported Version:</span><span className="font-mono">v{device.reported_version}</span>
              <span className="text-slate-500">Last Seen:</span><span>{device.last_seen_at ? new Date(device.last_seen_at).toLocaleString() : 'Never'}</span>
              <span className="text-slate-500">Last Sync:</span><span>{device.last_config_sync_at ? new Date(device.last_config_sync_at).toLocaleString() : 'Never'}</span>
            </div>
          </Card>
        </div>
      )}

      {tab === 'Configuration' && (
        <div className="space-y-4">
          <Card className="p-4">
            <h2 className="text-base font-semibold mb-3">Effective Resolved Configuration (Priority Order)</h2>
            <div className="overflow-x-auto">
              <table className="w-full text-left text-sm">
                <thead className="border-b border-slate-200 dark:border-slate-800 text-slate-500">
                  <tr>
                    <th className="p-2">Key</th>
                    <th className="p-2">Effective Value</th>
                    <th className="p-2">Source</th>
                    <th className="p-2">Priority</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-slate-100 dark:divide-slate-800">
                  {effective_config.map((item) => (
                    <tr key={item.key}>
                      <td className="p-2 font-mono font-medium">{item.key}</td>
                      <td className="p-2 font-mono max-w-md truncate">{JSON.stringify(item.value)}</td>
                      <td className="p-2"><Badge variant="info">{item.source}</Badge> <span className="text-slate-500 ml-1">{item.source_name}</span></td>
                      <td className="p-2">{item.priority}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </Card>

          <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
            <Card className="p-4">
              <h3 className="text-base font-semibold mb-2">Desired Snapshot (v{desired_config?.version_number ?? 0})</h3>
              <pre className="rounded bg-slate-50 p-3 text-xs font-mono overflow-x-auto dark:bg-slate-950">
                {JSON.stringify(desired_config?.config_snapshot ?? {}, null, 2)}
              </pre>
            </Card>
            <Card className="p-4">
              <h3 className="text-base font-semibold mb-2">Reported Snapshot (v{reported_config?.version_number ?? 0})</h3>
              {reported_config?.last_error && (
                <p className="mb-2 text-xs text-rose-600">{reported_config.last_error}</p>
              )}
              <pre className="rounded bg-slate-50 p-3 text-xs font-mono overflow-x-auto dark:bg-slate-950">
                {JSON.stringify(reported_config?.config_snapshot ?? {}, null, 2)}
              </pre>
            </Card>
          </div>
        </div>
      )}

      {tab === 'Deployment History' && (
        <Card className="p-4 text-xs">
          <p className="text-slate-500">Desired v{device.desired_version} / Reported v{device.reported_version}. See Activity Logs or Deployments page for full correlation history.</p>
        </Card>
      )}

      {tab === 'Application Info' && (
        <Card className="p-4 text-xs space-y-2">
          <div className="grid grid-cols-2 gap-2 max-w-md">
            <span className="text-slate-500">App Version:</span><span>{device.app_version}</span>
            <span className="text-slate-500">Version Code:</span><span>{device.app_version_code}</span>
            <span className="text-slate-500">Android OS:</span><span>{device.android_version}</span>
          </div>
        </Card>
      )}

      {tab === 'Connection History' && (
        <Card className="p-4 text-xs">
          <p>Current Status: <Badge variant={statusVariant(device.connection_status)}>{device.connection_status}</Badge></p>
          <p className="mt-2 text-slate-500">Last seen: {device.last_seen_at ? new Date(device.last_seen_at).toLocaleString() : 'Never'}</p>
        </Card>
      )}

      {tab === 'Activity Logs' && (
        <Card className="p-4">
          <div className="divide-y divide-slate-100 dark:divide-slate-800">
            {activities.map((act) => (
              <div key={act.id} className="flex items-center justify-between py-2.5 text-xs">
                <div>
                  <span className="font-semibold">{act.event_type}</span>
                  <p className="text-slate-500">{act.message}</p>
                </div>
                <div className="flex items-center gap-2">
                  {act.simulated && <Badge variant="sim">SIM</Badge>}
                  <span className="text-slate-400">{new Date(act.created_at).toLocaleString()}</span>
                </div>
              </div>
            ))}
          </div>
        </Card>
      )}
    </div>
  );
}

