import React, { useState } from 'react';
import { Link, useNavigate } from 'react-router-dom';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Plus, Search } from 'lucide-react';
import { api } from '@/services/api';
import type { Device, DeviceGroup, PaginatedResponse } from '@/types/api';
import {
  Badge,
  Button,
  Card,
  EmptyState,
  ErrorState,
  Input,
  Modal,
  PaginationBar,
  Select,
  Skeleton,
  statusVariant,
} from '@/components/ui';
import { useNotifications } from '@/hooks/useSseEvents';
import { useAuth } from '@/hooks/useAuth';

export function DevicesPage() {
  const qc = useQueryClient();
  const navigate = useNavigate();
  const { addToast } = useNotifications();
  const { health } = useAuth();

  const [page, setPage] = useState(1);
  const [search, setSearch] = useState('');
  const [connFilter, setConnFilter] = useState('');
  const [syncFilter, setSyncFilter] = useState('');
  const [groupFilter, setGroupFilter] = useState('');
  const [selectedIds, setSelectedIds] = useState<string[]>([]);
  const [createOpen, setCreateOpen] = useState(false);

  const [form, setForm] = useState({
    device_id: '',
    name: '',
    model: 'DS-4K-Pro',
    manufacturer: 'SignageTech',
    android_version: '13',
    app_version: '1.4.7',
    app_version_code: 6,
    location: '',
  });

  const queryParams = new URLSearchParams({
    page: String(page),
    page_size: '20',
  });
  if (search) queryParams.set('search', search);
  if (connFilter) queryParams.set('connection_status', connFilter);
  if (syncFilter) queryParams.set('sync_status', syncFilter);
  if (groupFilter) queryParams.set('group_id', groupFilter);

  const { data, isLoading, error, refetch } = useQuery({
    queryKey: ['devices', page, search, connFilter, syncFilter, groupFilter],
    queryFn: () => api.get<PaginatedResponse<Device>>(`/devices?${queryParams.toString()}`),
    refetchInterval: 5000,
  });

  const { data: groups } = useQuery({
    queryKey: ['device-groups'],
    queryFn: () => api.get<PaginatedResponse<DeviceGroup>>('/device-groups?page=1&page_size=100'),
  });

  const createMutation = useMutation({
    mutationFn: () => api.post<Device>('/devices', form),
    onSuccess: (d) => {
      addToast({ title: 'Device registered', description: d.device_id });
      setCreateOpen(false);
      qc.invalidateQueries({ queryKey: ['devices'] });
      qc.invalidateQueries({ queryKey: ['overview'] });
    },
    onError: (err) => {
      addToast({ title: 'Registration failed', description: (err as Error).message, variant: 'error' });
    },
  });

  const toggleSelect = (deviceId: string) => {
    setSelectedIds((prev) =>
      prev.includes(deviceId) ? prev.filter((id) => id !== deviceId) : [...prev, deviceId]
    );
  };

  const toggleAll = () => {
    if (!data?.items.length) return;
    if (selectedIds.length === data.items.length) {
      setSelectedIds([]);
    } else {
      setSelectedIds(data.items.map((d) => d.device_id));
    }
  };

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-2xl font-semibold tracking-tight">Android Devices</h1>
          <p className="text-sm text-slate-500 mt-0.5">
            Cari Device ID player untuk melihat status MQTT. Daftar ini diperbarui setiap 5 detik.
          </p>
        </div>
        <div className="flex items-center gap-2">
          {selectedIds.length > 0 && (
            <Button
              variant="secondary"
              size="sm"
              onClick={() => navigate(`/assignments?targets=${encodeURIComponent(selectedIds.join(','))}`)}
            >
              Bulk Assign ({selectedIds.length})
            </Button>
          )}
          <Button size="sm" onClick={() => setCreateOpen(true)}>
            <Plus className="h-4 w-4" /> Register Device
          </Button>
        </div>
      </div>

      <Card className="p-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h2 className="font-semibold">Status koneksi player Android</h2>
          <Badge variant={health?.mqtt_status?.toLowerCase() === 'connected' ? 'success' : 'warning'}>
            Backend ke broker: {health?.mqtt_status || 'Memeriksa'}
          </Badge>
        </div>
        <p className="mt-2 text-sm text-slate-600 dark:text-slate-300">
          Status backend di atas hanya menunjukkan koneksi server ke broker. Untuk melihat player ONLINE,
          daftarkan Device ID yang sama persis, simpan host/port/username/password MQTT di player, lalu buka
          kembali player. Jika player sudah terhubung sebelum didaftarkan, sambungkan ulang agar status
          ONLINE dikirim lagi.
        </p>
        <p className="mt-2 text-xs text-slate-500">
          UNKNOWN berarti belum ada pesan status dari player. OFFLINE berarti player mengirim status
          putus. Periksa kolom MQTT di samping Device ID.
        </p>
      </Card>

      {/* Filters */}
      <Card className="p-3">
        <div className="grid grid-cols-1 gap-2 sm:grid-cols-2 lg:grid-cols-4">
          <div className="relative">
            <Search className="absolute left-2.5 top-2 h-4 w-4 text-slate-400" />
            <Input
              className="pl-8"
              placeholder="Search ID, name, model, location..."
              value={search}
              onChange={(e) => {
                setSearch(e.target.value);
                setPage(1);
              }}
            />
          </div>
          <Select value={connFilter} onChange={(e) => { setConnFilter(e.target.value); setPage(1); }}>
            <option value="">Semua status MQTT</option>
            <option value="ONLINE">Online</option>
            <option value="OFFLINE">Offline</option>
            <option value="UNKNOWN">Unknown</option>
          </Select>
          <Select value={syncFilter} onChange={(e) => { setSyncFilter(e.target.value); setPage(1); }}>
            <option value="">All Sync Status</option>
            <option value="IN_SYNC">In Sync</option>
            <option value="OUT_OF_SYNC">Out of Sync</option>
            <option value="PENDING">Pending</option>
            <option value="FAILED">Failed</option>
          </Select>
          <Select value={groupFilter} onChange={(e) => { setGroupFilter(e.target.value); setPage(1); }}>
            <option value="">All Groups</option>
            {groups?.items.map((g) => (
              <option key={g.id} value={g.id}>{g.name}</option>
            ))}
          </Select>
        </div>
      </Card>

      {/* Table */}
      <Card className="overflow-hidden">
        {isLoading ? (
          <div className="p-4 space-y-2">
            {Array.from({ length: 5 }).map((_, i) => <Skeleton key={i} className="h-10" />)}
          </div>
        ) : error ? (
          <div className="p-4"><ErrorState message={(error as Error).message} onRetry={() => refetch()} /></div>
        ) : !data?.items.length ? (
          <div className="p-6">
            <EmptyState
              title={search || connFilter || syncFilter || groupFilter ? 'Tidak ada perangkat yang cocok' : 'Belum ada perangkat terdaftar'}
              description="Periksa filter dan Device ID. Jika belum terdaftar, pilih Register Device, lalu hubungkan player ke broker MQTT TLS dengan username yang sama."
            />
          </div>
        ) : (
          <>
            <div className="overflow-x-auto">
              <table className="w-full text-left text-sm">
                <thead className="border-b border-slate-200 bg-slate-50 text-slate-500 dark:border-slate-800 dark:bg-slate-900/60">
                  <tr>
                    <th className="p-3 w-8">
                      <input
                        type="checkbox"
                        checked={data.items.length > 0 && selectedIds.length === data.items.length}
                        onChange={toggleAll}
                      />
                    </th>
                    <th className="p-3 font-medium">Device</th>
                    <th className="p-3 font-medium">MQTT Player</th>
                    <th className="p-3 font-medium">Model / Android</th>
                    <th className="p-3 font-medium">App Version</th>
                    <th className="p-3 font-medium">Location</th>
                    <th className="p-3 font-medium">Desired / Reported</th>
                    <th className="p-3 font-medium">Sync Status</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-slate-100 dark:divide-slate-800">
                  {data.items.map((dev) => (
                    <tr key={dev.device_id} className="hover:bg-slate-50/70 dark:hover:bg-slate-800/40">
                      <td className="p-3">
                        <input
                          type="checkbox"
                          checked={selectedIds.includes(dev.device_id)}
                          onChange={() => toggleSelect(dev.device_id)}
                        />
                      </td>
                      <td className="p-3">
                        <Link to={`/devices/${dev.device_id}`} className="font-semibold text-sky-600 hover:underline dark:text-sky-400">
                          {dev.name}
                        </Link>
                        <div className="flex items-center gap-1.5 text-[11px] text-slate-500 font-mono mt-0.5">
                          <span>{dev.device_id}</span>
                          {dev.is_simulated && <Badge variant="sim">SIM</Badge>}
                        </div>
                      </td>
                      <td className="p-3 whitespace-nowrap">
                        <Badge variant={statusVariant(dev.connection_status)}>{dev.connection_status}</Badge>
                        <div className="mt-1 text-[11px] text-slate-500">
                          {dev.last_seen_at ? `Terakhir: ${new Date(dev.last_seen_at).toLocaleString()}` : 'Belum ada status'}
                        </div>
                      </td>
                      <td className="p-3">
                        <div>{dev.model}</div>
                        <div className="text-[11px] text-slate-500">Android {dev.android_version}</div>
                      </td>
                      <td className="p-3">
                        v{dev.app_version} <span className="text-slate-400">({dev.app_version_code})</span>
                      </td>
                      <td className="p-3">{dev.location}</td>
                      <td className="p-3 font-mono">
                        v{dev.desired_version} / v{dev.reported_version}
                      </td>
                      <td className="p-3">
                        <Badge variant={statusVariant(dev.sync_status)}>{dev.sync_status}</Badge>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
            <PaginationBar page={data.page} totalPages={data.total_pages} total={data.total} onPageChange={setPage} />
          </>
        )}
      </Card>

      <Modal open={createOpen} onClose={() => setCreateOpen(false)} title="Register New Device">
        <form
          onSubmit={(e) => {
            e.preventDefault();
            createMutation.mutate();
          }}
          className="space-y-3"
        >
          <div className="grid grid-cols-2 gap-3">
            <div>
              <label className="block text-xs font-medium mb-1">Device ID</label>
              <Input required value={form.device_id} onChange={(e) => setForm({ ...form, device_id: e.target.value })} placeholder="android-pos-009" />
            </div>
            <div>
              <label className="block text-xs font-medium mb-1">Display Name</label>
              <Input required value={form.name} onChange={(e) => setForm({ ...form, name: e.target.value })} placeholder="Store Lobby 09" />
            </div>
            <div>
              <label className="block text-xs font-medium mb-1">Model</label>
              <Input required value={form.model} onChange={(e) => setForm({ ...form, model: e.target.value })} />
            </div>
            <div>
              <label className="block text-xs font-medium mb-1">Manufacturer</label>
              <Input required value={form.manufacturer} onChange={(e) => setForm({ ...form, manufacturer: e.target.value })} />
            </div>
            <div>
              <label className="block text-xs font-medium mb-1">Android Version</label>
              <Input required value={form.android_version} onChange={(e) => setForm({ ...form, android_version: e.target.value })} />
            </div>
            <div>
              <label className="block text-xs font-medium mb-1">App Version</label>
              <Input required value={form.app_version} onChange={(e) => setForm({ ...form, app_version: e.target.value })} />
            </div>
            <div>
              <label className="block text-xs font-medium mb-1">Version Code</label>
              <Input type="number" required value={form.app_version_code} onChange={(e) => setForm({ ...form, app_version_code: Number(e.target.value) })} />
            </div>
            <div>
              <label className="block text-xs font-medium mb-1">Location</label>
              <Input required value={form.location} onChange={(e) => setForm({ ...form, location: e.target.value })} placeholder="Jakarta" />
            </div>
          </div>
          <div className="flex justify-end gap-2 pt-2">
            <Button type="button" variant="outline" onClick={() => setCreateOpen(false)}>Cancel</Button>
            <Button type="submit" disabled={createMutation.isPending}>
              {createMutation.isPending ? 'Saving...' : 'Register'}
            </Button>
          </div>
        </form>
      </Modal>
    </div>
  );
}

