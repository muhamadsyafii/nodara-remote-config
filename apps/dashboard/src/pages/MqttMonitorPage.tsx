import { useEffect, useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Pause, Play, Send, Trash2 } from 'lucide-react';
import { api } from '@/services/api';
import { useAuth } from '@/hooks/useAuth';
import type { MqttMonitorData } from '@/types/api';
import { Badge, Button, Card, Input, Select, statusVariant } from '@/components/ui';

export function MqttMonitorPage() {
  const qc = useQueryClient();
  const { hasPermission } = useAuth();
  const [paused, setPaused] = useState(false);
  const [topic, setTopic] = useState('');
  const [testMessage, setTestMessage] = useState('halo dashboard');
  const [deviceFilter, setDeviceFilter] = useState('');
  const [directionFilter, setDirectionFilter] = useState('');

  const params = new URLSearchParams({ limit: '100' });
  if (deviceFilter) params.set('device_id', deviceFilter);
  if (directionFilter) params.set('direction', directionFilter);

  const { data } = useQuery({
    queryKey: ['mqtt-monitor', deviceFilter, directionFilter],
    queryFn: () => api.get<MqttMonitorData>(`/mqtt-monitor?${params.toString()}`),
    refetchInterval: paused ? false : 3000,
  });

  useEffect(() => { if (data?.monitor_topic) setTopic(data.monitor_topic); }, [data?.monitor_topic]);

  const topicMutation = useMutation({
    mutationFn: () => api.put<{ monitor_topic: string }>('/mqtt-monitor', { topic: topic.trim() }),
    onSuccess: () => qc.invalidateQueries({ queryKey: ['mqtt-monitor'] }),
  });

  const clearMutation = useMutation({
    mutationFn: () => api.delete('/mqtt-monitor'),
    onSuccess: () => qc.invalidateQueries({ queryKey: ['mqtt-monitor'] }),
  });

  const publishMutation = useMutation({
    mutationFn: () => api.post<{ topic: string; correlation_id: string; status: string }>('/mqtt-monitor/publish', { message: testMessage.trim() }),
    onSuccess: () => qc.invalidateQueries({ queryKey: ['mqtt-monitor'] }),
  });

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <div className="flex items-center gap-2">
            <h1 className="text-2xl font-semibold tracking-tight">MQTT Transport Monitor</h1>
            <Badge variant={statusVariant(data?.stats.state || 'MOCK_TRANSPORT')}>
              {data?.stats.state || 'MOCK_TRANSPORT'}
            </Badge>
          </div>
          <p className="text-sm text-slate-500 mt-0.5">
            Pesan masuk dari topik uji dan pesan keluar aplikasi. Payload JSON sensitif disamarkan.
          </p>
        </div>
        <div className="flex gap-2">
          <Button variant="outline" size="sm" onClick={() => setPaused((p) => !p)}>
            {paused ? <Play className="h-3.5 w-3.5" /> : <Pause className="h-3.5 w-3.5" />}
            {paused ? 'Resume' : 'Pause'}
          </Button>
          <Button variant="outline" size="sm" onClick={() => clearMutation.mutate()}>
            <Trash2 className="h-3.5 w-3.5" /> Clear Display
          </Button>
        </div>
      </div>

      <Card className="p-3 text-sm space-y-2">
        <label htmlFor="monitor-topic" className="block font-semibold">Topik yang didengarkan</label>
        <div className="flex flex-wrap gap-2">
          <Input id="monitor-topic" className="min-w-60 flex-1 font-mono" value={topic} onChange={(event) => setTopic(event.target.value)} disabled={!hasPermission('edit_configuration') || !data?.monitor_topic} placeholder="contoh: nodara/test/manual" />
          {hasPermission('edit_configuration') && <Button variant="secondary" disabled={topicMutation.isPending || !topic.trim() || topic.trim() === data?.monitor_topic} onClick={() => topicMutation.mutate()}>Simpan &amp; dengarkan</Button>}
        </div>
        <p className="text-slate-500">Kirim pesan MQTT dari PC lain ke topik ini. Gunakan satu topik persis tanpa wildcard; pilihan tersimpan setelah restart backend. Pesan masuk tampil sebagai INBOUND / RECEIVED_MQTT.</p>
        {topicMutation.isError && <p role="alert" className="text-rose-600">Gagal mengganti topik. Periksa format, izin akun, dan koneksi broker.</p>}
        {topicMutation.isSuccess && <p role="status" className="text-emerald-600">Topik monitor tersimpan.</p>}
      </Card>

      <Card className="p-3 text-sm space-y-2">
        <label htmlFor="monitor-test-message" className="block font-semibold">Kirim pesan uji melalui API</label>
        <div className="flex flex-wrap gap-2">
          <Input id="monitor-test-message" className="min-w-60 flex-1" value={testMessage} onChange={(event) => setTestMessage(event.target.value)} maxLength={256} placeholder="Pesan uji tanpa data rahasia" />
          <Button
            variant="secondary"
            disabled={!hasPermission('edit_configuration') || data?.stats.state !== 'CONNECTED' || !data?.monitor_topic?.startsWith('nodara/test/') || !testMessage.trim() || publishMutation.isPending}
            onClick={() => publishMutation.mutate()}
          >
            <Send className="h-3.5 w-3.5" /> Kirim tes
          </Button>
        </div>
        <p className="text-slate-500">API mengirim JSON ke topik monitor yang tersimpan, hanya jika topik berada di bawah <code>nodara/test/</code>. Pesan uji tidak dikirim ke topik konfigurasi player. Balasan QUEUED berarti pesan masuk antrean klien MQTT; tunggu baris INBOUND untuk memastikan broker mengirimkannya kembali.</p>
        {publishMutation.isError && <p role="alert" className="text-rose-600">Gagal mengirim pesan uji: {publishMutation.error.message}</p>}
        {publishMutation.isSuccess && <p role="status" className="text-emerald-600">Pesan masuk antrean MQTT. Periksa baris INBOUND di bawah.</p>}
      </Card>

      {/* Counters */}
      <div className="grid grid-cols-2 gap-3 sm:grid-cols-4">
        <Card className="p-3">
          <span className="text-xs text-slate-500">Client ID</span>
          <p className="font-mono text-base font-semibold mt-1">{data?.stats.client_id || 'rcp-server-01'}</p>
        </Card>
        <Card className="p-3">
          <span className="text-xs text-slate-500">Queued</span>
          <p className="text-xl font-semibold mt-1">{data?.stats.published_count ?? 0}</p>
        </Card>
        <Card className="p-3">
          <span className="text-xs text-slate-500">Received</span>
          <p className="text-xl font-semibold mt-1">{data?.stats.received_count ?? 0}</p>
        </Card>
        <Card className="p-3">
          <span className="text-xs text-slate-500">Failed</span>
          <p className="text-xl font-semibold text-rose-600 mt-1">{data?.stats.failed_count ?? 0}</p>
        </Card>
      </div>

      {/* Filters */}
      <Card className="p-3 flex flex-wrap gap-2">
        <Input
          className="max-w-xs"
          placeholder="Filter by Device ID..."
          value={deviceFilter}
          onChange={(e) => setDeviceFilter(e.target.value)}
        />
        <Select value={directionFilter} onChange={(e) => setDirectionFilter(e.target.value)}>
          <option value="">All Directions</option>
          <option value="OUTBOUND">Outbound</option>
          <option value="INBOUND">Inbound</option>
        </Select>
      </Card>

      {/* Message Stream */}
      <Card className="overflow-hidden">
        <div className="overflow-x-auto">
          <table className="w-full text-left text-sm">
            <thead className="border-b border-slate-200 bg-slate-50 text-slate-500 dark:border-slate-800 dark:bg-slate-900/60">
              <tr>
                <th className="p-3">Time</th>
                <th className="p-3">Dir</th>
                <th className="p-3">Topic</th>
                <th className="p-3">QoS</th>
                <th className="p-3">Status</th>
                <th className="p-3">Sanitized Payload</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-100 dark:divide-slate-800">
              {!data?.messages.length ? (
                <tr>
                  <td colSpan={6} className="p-6 text-center text-slate-500">
                    Belum ada pesan. Kirim pesan ke topik yang ditampilkan di atas atau buat deployment dari aplikasi.
                  </td>
                </tr>
              ) : (
                data.messages.map((m) => (
                  <tr key={m.id}>
                    <td className="p-3 whitespace-nowrap text-slate-500">{new Date(m.created_at).toLocaleTimeString()}</td>
                    <td className="p-3"><Badge variant={m.direction === 'OUTBOUND' ? 'info' : 'neutral'}>{m.direction}</Badge></td>
                    <td className="p-3 font-mono text-[11px]">{m.topic}</td>
                    <td className="p-3 font-mono">QoS {m.qos}</td>
                    <td className="p-3"><Badge variant={statusVariant(m.ack_status)}>{m.ack_status}</Badge></td>
                    <td className="p-3 font-mono text-[11px] max-w-md truncate">{JSON.stringify(m.sanitized_payload)}</td>
                  </tr>
                ))
              )}
            </tbody>
          </table>
        </div>
      </Card>
    </div>
  );
}

