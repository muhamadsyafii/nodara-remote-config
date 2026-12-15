import { useQuery } from '@tanstack/react-query';
import { Link } from 'react-router-dom';
import {
  BarChart,
  Bar,
  LineChart,
  Line,
  XAxis,
  YAxis,
  CartesianGrid,
  Tooltip,
  ResponsiveContainer,
  PieChart,
  Pie,
  Cell,
} from 'recharts';
import { api } from '@/services/api';
import type { AuditLog, Deployment, OverviewMetrics, PaginatedResponse } from '@/types/api';
import { Badge, Card, ErrorState, Skeleton, statusVariant } from '@/components/ui';

const PIE_COLORS = ['#0284c7', '#10b981', '#f59e0b', '#6366f1', '#ec4899'];

export function OverviewPage() {
  const { data: metrics, isLoading, error, refetch } = useQuery({
    queryKey: ['overview'],
    queryFn: () => api.get<OverviewMetrics>('/overview'),
    refetchInterval: 5000,
  });

  const { data: recentDeployments } = useQuery({
    queryKey: ['deployments', 'recent'],
    queryFn: () => api.get<PaginatedResponse<Deployment>>('/deployments?page=1&page_size=5'),
  });

  const { data: recentAudits } = useQuery({
    queryKey: ['audit-logs', 'recent'],
    queryFn: () => api.get<PaginatedResponse<AuditLog>>('/audit-logs?page=1&page_size=5'),
  });

  if (isLoading) {
    return (
      <div className="space-y-4">
        <div className="grid grid-cols-2 gap-3 sm:grid-cols-5">
          {Array.from({ length: 10 }).map((_, i) => (
            <Skeleton key={i} className="h-20" />
          ))}
        </div>
        <Skeleton className="h-72" />
      </div>
    );
  }

  if (error || !metrics) {
    return <ErrorState message={(error as Error)?.message || 'Failed to load overview metrics'} onRetry={() => refetch()} />;
  }

  const cards = [
    { label: 'Total Devices', value: metrics.total_devices },
    { label: 'Online Devices', value: metrics.online_devices, accent: 'text-emerald-600 dark:text-emerald-400' },
    { label: 'Offline Devices', value: metrics.offline_devices, accent: 'text-rose-600 dark:text-rose-400' },
    { label: 'Unknown Devices', value: metrics.unknown_devices },
    { label: 'Device Groups', value: metrics.total_device_groups },
    { label: 'Active Profiles', value: metrics.active_profiles },
    { label: 'Pending Deployments', value: metrics.pending_deployments, accent: 'text-amber-600 dark:text-amber-400' },
    { label: 'Applied Configs', value: metrics.applied_configurations, accent: 'text-emerald-600 dark:text-emerald-400' },
    { label: 'Failed Configs', value: metrics.failed_configurations, accent: 'text-rose-600 dark:text-rose-400' },
    { label: 'Config Drift', value: metrics.configuration_drift, accent: 'text-amber-600 dark:text-amber-400' },
  ];

  return (
    <div className="space-y-6">
      <div>
        <h1 className="text-2xl font-semibold tracking-tight">Remote Config untuk Player Android</h1>
        <p className="text-sm text-slate-500 mt-0.5">
          Pilih player, kirim JSON konfigurasi melalui MQTT, lalu lihat konfirmasi dari player.
        </p>
      </div>

      <Card className="p-5 space-y-4 border-sky-200 dark:border-sky-900">
        <div>
          <h2 className="text-lg font-semibold">Mulai dari sini</h2>
          <p className="mt-1 text-sm text-slate-500">Untuk tes pertama, cukup satu player dan satu parameter. Template dan grup bisa dipakai nanti.</p>
        </div>
        <div className="grid gap-3 md:grid-cols-2 xl:grid-cols-4">
          {[
            { step: '1', title: 'Cek player', body: 'Pastikan Device ID terdaftar dan status MQTT Player ONLINE.', to: '/devices', action: 'Lihat player' },
            { step: '2', title: 'Daftarkan key', body: 'Sekali saja untuk setiap nama parameter baru, misalnya is_auto_restart.', to: '/remote-config', action: 'Daftar parameter' },
            { step: '3', title: 'Kirim JSON', body: 'Pilih satu atau banyak player, isi nilai JSON, lalu klik Kirim ke Player.', to: '/assignments', action: 'Kirim config' },
            { step: '4', title: 'Periksa hasil', body: 'Lihat status APPLIED dan versi yang dilaporkan player.', to: '/deployments', action: 'Status pengiriman' },
          ].map((item) => (
            <div key={item.step} className="rounded-xl border border-slate-200 bg-slate-50/70 p-4 dark:border-slate-800 dark:bg-slate-900/60">
              <span className="text-xs font-bold text-sky-600 dark:text-sky-400">LANGKAH {item.step}</span>
              <h3 className="mt-1 font-semibold">{item.title}</h3>
              <p className="mt-1 min-h-12 text-sm text-slate-500">{item.body}</p>
              <Link to={item.to} className="mt-3 inline-flex text-sm font-semibold text-sky-600 hover:underline dark:text-sky-400">{item.action} →</Link>
            </div>
          ))}
        </div>
        <p className="text-xs text-slate-500">Template Config bersifat opsional untuk menyimpan JSON yang sering dipakai. APPLIED berarti JSON sudah diterima dan disimpan player; suatu flag mengubah perilaku hanya jika kode Android membacanya.</p>
      </Card>

      {/* 10 Summary Metrics */}
      <div className="grid grid-cols-2 gap-3 sm:grid-cols-3 lg:grid-cols-5">
        {cards.map((c) => (
          <Card key={c.label} className="p-4">
            <p className="text-xs text-slate-500 dark:text-slate-400">{c.label}</p>
            <p className={`mt-1.5 text-2xl font-semibold tracking-tight ${c.accent || ''}`}>{c.value}</p>
          </Card>
        ))}
      </div>

      {/* Charts */}
      <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
        <Card className="p-4">
          <h2 className="text-base font-semibold mb-3">Device Connectivity Trend</h2>
          <div className="h-60">
            <ResponsiveContainer width="100%" height="100%">
              <LineChart data={metrics.connectivity_trend}>
                <CartesianGrid strokeDasharray="3 3" strokeOpacity={0.2} />
                <XAxis dataKey="label" tick={{ fontSize: 11 }} />
                <YAxis tick={{ fontSize: 11 }} />
                <Tooltip />
                <Line type="monotone" dataKey="online" stroke="#10b981" strokeWidth={2} name="Online" />
                <Line type="monotone" dataKey="offline" stroke="#f43f5e" strokeWidth={2} name="Offline" />
              </LineChart>
            </ResponsiveContainer>
          </div>
        </Card>

        <Card className="p-4">
          <h2 className="text-base font-semibold mb-3">Configuration Deployment Trend</h2>
          <div className="h-60">
            <ResponsiveContainer width="100%" height="100%">
              <BarChart data={metrics.deployment_trend}>
                <CartesianGrid strokeDasharray="3 3" strokeOpacity={0.2} />
                <XAxis dataKey="label" tick={{ fontSize: 11 }} />
                <YAxis tick={{ fontSize: 11 }} />
                <Tooltip />
                <Bar dataKey="applied" fill="#10b981" name="Applied" radius={[3, 3, 0, 0]} />
                <Bar dataKey="pending" fill="#f59e0b" name="Pending" radius={[3, 3, 0, 0]} />
                <Bar dataKey="failed" fill="#f43f5e" name="Failed" radius={[3, 3, 0, 0]} />
              </BarChart>
            </ResponsiveContainer>
          </div>
        </Card>

        <Card className="p-4">
          <h2 className="text-base font-semibold mb-3">Android App Version Distribution</h2>
          <div className="h-56">
            <ResponsiveContainer width="100%" height="100%">
              <PieChart>
                <Pie
                  data={metrics.app_version_distribution}
                  dataKey="count"
                  nameKey="name"
                  cx="50%"
                  cy="50%"
                  outerRadius={75}
                  label={({ name, value }) => `v${name}: ${value}`}
                >
                  {metrics.app_version_distribution.map((_, idx) => (
                    <Cell key={idx} fill={PIE_COLORS[idx % PIE_COLORS.length]} />
                  ))}
                </Pie>
                <Tooltip />
              </PieChart>
            </ResponsiveContainer>
          </div>
        </Card>

        <Card className="p-4">
          <h2 className="text-base font-semibold mb-3">Device Distribution by Group</h2>
          <div className="h-56">
            <ResponsiveContainer width="100%" height="100%">
              <BarChart data={metrics.group_distribution} layout="vertical">
                <CartesianGrid strokeDasharray="3 3" strokeOpacity={0.2} />
                <XAxis type="number" tick={{ fontSize: 11 }} />
                <YAxis dataKey="name" type="category" width={120} tick={{ fontSize: 11 }} />
                <Tooltip />
                <Bar dataKey="count" fill="#0284c7" name="Devices" radius={[0, 3, 3, 0]} />
              </BarChart>
            </ResponsiveContainer>
          </div>
        </Card>
      </div>

      {/* Recent Activity */}
      <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
        <Card className="p-4">
          <h2 className="text-base font-semibold mb-3">Recent Deployments</h2>
          {!recentDeployments?.items.length ? (
            <p className="text-sm text-slate-500 mt-0.5">No deployments recorded yet.</p>
          ) : (
            <div className="divide-y divide-slate-100 dark:divide-slate-800">
              {recentDeployments.items.map((dep) => (
                <div key={dep.id} className="flex items-center justify-between py-2.5 text-xs">
                  <div>
                    <p className="font-medium">v{dep.version_number} • {dep.target_type}</p>
                    <p className="text-slate-500 truncate max-w-xs">{dep.change_reason}</p>
                  </div>
                  <Badge variant={statusVariant(dep.status)}>{dep.status}</Badge>
                </div>
              ))}
            </div>
          )}
        </Card>

        <Card className="p-4">
          <h2 className="text-base font-semibold mb-3">Recent Administrator Activity</h2>
          {!recentAudits?.items.length ? (
            <p className="text-sm text-slate-500 mt-0.5">No administrator activity yet.</p>
          ) : (
            <div className="divide-y divide-slate-100 dark:divide-slate-800">
              {recentAudits.items.map((log) => (
                <div key={log.id} className="flex items-center justify-between py-2.5 text-xs">
                  <div>
                    <p className="font-medium">{log.action}</p>
                    <p className="text-slate-500">{log.actor_email} • {log.resource_type}</p>
                  </div>
                  {log.simulated && <Badge variant="sim">SIM</Badge>}
                </div>
              ))}
            </div>
          )}
        </Card>
      </div>
    </div>
  );
}

