import { useEffect, useState } from 'react';
import { useSearchParams, useNavigate } from 'react-router-dom';
import { Link } from 'react-router-dom';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Eye, Rocket, AlertTriangle } from 'lucide-react';
import { api } from '@/services/api';
import type {
  AssignmentPreview,
  AssignmentTargetType,
  ConfigAssignment,
  ConfigProfile,
  Deployment,
  Device,
  DeviceGroup,
  PaginatedResponse,
} from '@/types/api';
import { Badge, Button, Card, Input, Select, statusVariant } from '@/components/ui';
import { DiffViewer } from '@/components/DiffViewer';
import { JsonEditor } from '@/components/JsonEditor';
import { useNotifications } from '@/hooks/useSseEvents';

export function AssignmentsPage() {
  const qc = useQueryClient();
  const navigate = useNavigate();
  const [searchParams] = useSearchParams();
  const { addToast } = useNotifications();

  const [targetType, setTargetType] = useState<AssignmentTargetType>('SINGLE_DEVICE');
  const [targetIds, setTargetIds] = useState<string[]>([]);
  const [selectedProfileId, setSelectedProfileId] = useState('');
  const [configValues, setConfigValues] = useState<Record<string, unknown>>({});
  const [jsonValid, setJsonValid] = useState(true);
  const [priority, setPriority] = useState(100);
  const [changeReason, setChangeReason] = useState('Kirim remote config dari dashboard');
  const [assignmentName, setAssignmentName] = useState('');
  const [preview, setPreview] = useState<AssignmentPreview | null>(null);

  useEffect(() => {
    const t = searchParams.get('targets');
    if (t) {
      const ids = t.split(',').filter(Boolean);
      if (ids.length > 1) {
        setTargetType('MULTIPLE_DEVICES');
        setTargetIds(ids);
      } else if (ids.length === 1) {
        setTargetType('SINGLE_DEVICE');
        setTargetIds(ids);
      }
    }
  }, [searchParams]);

  const { data: devices } = useQuery({
    queryKey: ['devices', 'for-assign'],
    queryFn: () => api.get<PaginatedResponse<Device>>('/devices?page=1&page_size=200'),
  });

  const { data: groups } = useQuery({
    queryKey: ['device-groups'],
    queryFn: () => api.get<PaginatedResponse<DeviceGroup>>('/device-groups?page=1&page_size=100'),
  });

  const { data: profiles } = useQuery({
    queryKey: ['profiles'],
    queryFn: () => api.get<PaginatedResponse<ConfigProfile>>('/configuration-profiles?page=1&page_size=50'),
  });

  const { data: assignments } = useQuery({
    queryKey: ['assignments'],
    queryFn: () => api.get<PaginatedResponse<ConfigAssignment>>('/assignments?page=1&page_size=50'),
  });

  const previewMutation = useMutation({
    mutationFn: () =>
      api.post<AssignmentPreview>('/assignments/preview', {
        target_type: targetType,
        target_ids: targetType === 'ALL_DEVICES' ? [] : targetIds,
        config_values: configValues,
        priority,
      }),
    onSuccess: (res) => setPreview(res),
    onError: (err) => addToast({ title: 'Preview failed', description: (err as Error).message, variant: 'error' }),
  });

  const deployMutation = useMutation({
    mutationFn: () =>
      api.post<Deployment>('/deployments', {
        target_type: targetType,
        target_ids: targetType === 'ALL_DEVICES' ? [] : targetIds,
        profile_id: selectedProfileId || null,
        config_values: configValues,
        change_reason: changeReason,
      }),
    onSuccess: (dep) => {
      addToast({ title: 'Deployment dispatched', description: `Revision v${dep.version_number} -> ${dep.total_targets} device(s)` });
      qc.invalidateQueries({ queryKey: ['deployments'] });
      qc.invalidateQueries({ queryKey: ['devices'] });
      qc.invalidateQueries({ queryKey: ['overview'] });
      navigate('/deployments');
    },
    onError: (err) => addToast({ title: 'Deployment blocked', description: (err as Error).message, variant: 'error' }),
  });

  const saveMutation = useMutation({
    mutationFn: () => api.post<ConfigAssignment>('/assignments', {
      name: assignmentName.trim(),
      description: changeReason.trim(),
      target_type: targetType,
      target_ids: targetType === 'ALL_DEVICES' ? [] : targetIds,
      profile_id: selectedProfileId || null,
      config_values: configValues,
      priority,
    }),
    onSuccess: (rule) => {
      addToast({ title: 'Aturan tersimpan', description: `${rule.name} siap dipakai untuk deployment` });
      qc.invalidateQueries({ queryKey: ['assignments'] });
      setAssignmentName('');
      setConfigValues({});
      setPreview(null);
    },
    onError: (err) => addToast({ title: 'Gagal menyimpan aturan', description: (err as Error).message, variant: 'error' }),
  });

  const handleProfileSelect = (pid: string) => {
    setSelectedProfileId(pid);
    const found = profiles?.items.find((p) => p.id === pid);
    if (found) {
      setConfigValues(found.values);
    } else {
      setConfigValues({});
    }
    setPreview(null);
  };

  const toggleTarget = (id: string) => {
    setPreview(null);
    if (targetType === 'SINGLE_DEVICE') {
      setTargetIds([id]);
    } else {
      setTargetIds((prev) => (prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]));
    }
  };

  return (
    <div className="space-y-6">
      <div>
        <h1 className="text-2xl font-semibold tracking-tight">Kirim Remote Config ke Player</h1>
        <p className="text-sm text-slate-500 mt-0.5">
          Pilih player tujuan, isi JSON dari parameter yang sudah terdaftar, lalu kirim. Template dan aturan tersimpan bersifat opsional.
        </p>
      </div>

      <Card className="p-4 border-sky-200 dark:border-sky-900">
        <p className="text-sm font-semibold">Cara cepat untuk player yang baru tersambung</p>
        <p className="mt-1 text-sm text-slate-600 dark:text-slate-300">
          Pilih <strong>Satu player</strong>, centang Device ID yang ONLINE, isi contoh JSON seperti <code>{'{"is_auto_restart":false}'}</code>,
          lalu klik <strong>Periksa tujuan</strong> dan <strong>Kirim ke Player</strong>. Nama key harus sudah ada di{' '}
          <Link to="/remote-config" className="font-semibold text-sky-600 hover:underline dark:text-sky-400">Daftar Parameter</Link>.
        </p>
      </Card>

      <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
        {/* Builder */}
        <Card className="p-4 space-y-4">
          <h2 className="text-base font-semibold">1. Pilih tujuan dan isi JSON</h2>

          <div className="grid grid-cols-2 gap-3">
            <div>
              <label className="block text-xs font-medium mb-1">Kirim ke</label>
              <Select
                className="w-full"
                value={targetType}
                onChange={(e) => {
                  setTargetType(e.target.value as AssignmentTargetType);
                  setTargetIds([]);
                  setPreview(null);
                }}
              >
                <option value="SINGLE_DEVICE">Satu player</option>
                <option value="MULTIPLE_DEVICES">Beberapa player</option>
                <option value="DEVICE_GROUP">Grup player</option>
                <option value="ALL_DEVICES">Semua player</option>
              </Select>
            </div>
            <div>
              <label className="block text-xs font-medium mb-1">Prioritas aturan</label>
              <Input type="number" value={priority} onChange={(e) => { setPriority(Number(e.target.value)); setPreview(null); }} />
            </div>
          </div>

          {targetType === 'DEVICE_GROUP' && (
            <div>
              <label className="block text-xs font-medium mb-1">Select Group(s)</label>
              <div className="max-h-36 overflow-y-auto rounded border border-slate-200 p-2 space-y-1 dark:border-slate-800">
                {groups?.items.map((g) => (
                  <label key={g.id} className="flex items-center gap-2 text-xs cursor-pointer">
                    <input
                      type="checkbox"
                      checked={targetIds.includes(g.id)}
                      onChange={() => toggleTarget(g.id)}
                    />
                    <span className="font-medium">{g.name}</span>
                    <span className="text-slate-400">({g.member_device_ids.length} devices)</span>
                  </label>
                ))}
              </div>
            </div>
          )}

          {(targetType === 'SINGLE_DEVICE' || targetType === 'MULTIPLE_DEVICES') && (
            <div>
              <label className="block text-xs font-medium mb-1">
                Select Device{targetType === 'MULTIPLE_DEVICES' ? 's' : ''} ({targetIds.length} selected)
              </label>
              <div className="max-h-40 overflow-y-auto rounded border border-slate-200 p-2 space-y-1 dark:border-slate-800">
                {devices?.items.map((d) => (
                  <label key={d.device_id} className="flex items-center justify-between gap-2 text-xs cursor-pointer">
                    <span className="flex items-center gap-2">
                      <input
                        type={targetType === 'SINGLE_DEVICE' ? 'radio' : 'checkbox'}
                        name="single-dev"
                        checked={targetIds.includes(d.device_id)}
                        onChange={() => toggleTarget(d.device_id)}
                      />
                      <span>{d.name}</span>
                      <span className="font-mono text-slate-400">({d.device_id})</span>
                    </span>
                    <Badge variant={statusVariant(d.connection_status)}>{d.connection_status}</Badge>
                  </label>
                ))}
              </div>
            </div>
          )}

          <div>
              <label className="block text-xs font-medium mb-1">Pakai template (opsional)</label>
            <Select className="w-full" value={selectedProfileId} onChange={(e) => handleProfileSelect(e.target.value)}>
              <option value="">— Tulis JSON sendiri —</option>
              {profiles?.items.filter((p) => p.status === 'PUBLISHED').map((p) => (
                <option key={p.id} value={p.id}>{p.name} ({p.status})</option>
              ))}
            </Select>
          </div>

          <div>
            <label className="block text-xs font-medium mb-1">Nilai yang dikirim (JSON)</label>
            <JsonEditor
              value={configValues}
              rows={7}
              onChange={(parsed, valid) => {
                setJsonValid(valid);
                if (valid && parsed && typeof parsed === 'object') {
                  setConfigValues(parsed as Record<string, unknown>);
                  setPreview(null);
                }
              }}
            />
            <p className="mt-1 text-xs text-slate-500">Key baru didaftarkan sekali di <Link to="/remote-config" className="text-sky-600 hover:underline dark:text-sky-400">Daftar Parameter</Link>. JSON penuh dikirim lewat TLS, atau lewat mode plaintext development yang diaktifkan secara khusus.</p>
            <p className="mt-1 text-xs text-amber-700 dark:text-amber-300">Pada integrasi Android yang diuji saat ini, hanya <code>is_auto_restart</code> yang sudah dibaca untuk mengubah perilaku player. Key lain diterima dan disimpan; perilakunya perlu dihubungkan di kode Android.</p>
          </div>

          <div>
            <label className="block text-xs font-medium mb-1">Nama aturan tersimpan (opsional)</label>
            <Input value={assignmentName} onChange={(e) => setAssignmentName(e.target.value)} placeholder="Contoh: Player lobby Jakarta" />
          </div>

          <div>
            <label className="block text-xs font-medium mb-1">Catatan pengiriman</label>
            <Input value={changeReason} onChange={(e) => setChangeReason(e.target.value)} />
          </div>

          <div className="flex gap-2">
            <Button
              variant="secondary"
              disabled={!jsonValid || !assignmentName.trim() || saveMutation.isPending || (targetType !== 'ALL_DEVICES' && targetIds.length === 0)}
              onClick={() => saveMutation.mutate()}
            >
              {saveMutation.isPending ? 'Menyimpan...' : 'Simpan sebagai aturan'}
            </Button>
            <Button
              variant="outline"
              disabled={!jsonValid || previewMutation.isPending}
              onClick={() => previewMutation.mutate()}
            >
              <Eye className="h-4 w-4" /> Periksa tujuan
            </Button>
            <Button
              disabled={!jsonValid || deployMutation.isPending || (targetType !== 'ALL_DEVICES' && targetIds.length === 0) || (preview !== null && !preview.can_deploy)}
              onClick={() => deployMutation.mutate()}
            >
              <Rocket className="h-4 w-4" /> {deployMutation.isPending ? 'Mengirim...' : 'Kirim ke Player'}
            </Button>
          </div>
        </Card>

        {/* Preview Panel */}
        <Card className="p-4 space-y-4">
          <h2 className="text-base font-semibold">2. Periksa player yang menerima</h2>
          {!preview ? (
            <p className="text-xs text-slate-500 py-8 text-center">
              Klik &ldquo;Periksa tujuan&rdquo; untuk melihat jumlah player, status koneksi, dan potensi konflik sebelum mengirim.
            </p>
          ) : (
            <div className="space-y-4 text-xs">
              <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
                <div className="rounded border border-slate-200 p-2.5 dark:border-slate-800">
                  <span className="text-slate-500">Affected</span>
                  <p className="text-base font-semibold">{preview.affected_device_count}</p>
                </div>
                <div className="rounded border border-slate-200 p-2.5 dark:border-slate-800">
                  <span className="text-slate-500">Online</span>
                  <p className="text-base font-semibold text-emerald-600">{preview.online_device_count}</p>
                </div>
                <div className="rounded border border-slate-200 p-2.5 dark:border-slate-800">
                  <span className="text-slate-500">Offline</span>
                  <p className="text-base font-semibold text-amber-600">{preview.offline_device_count}</p>
                </div>
                <div className="rounded border border-slate-200 p-2.5 dark:border-slate-800">
                  <span className="text-slate-500">Risk Level</span>
                  <p className="mt-1"><Badge variant={statusVariant(preview.risk_level)}>{preview.risk_level}</Badge></p>
                </div>
              </div>

              {preview.conflicts.length > 0 && (
                <div className="rounded-md border border-rose-300 bg-rose-50 p-3 text-rose-800 dark:border-rose-900 dark:bg-rose-950/30 dark:text-rose-300">
                  <div className="flex items-center gap-1.5 font-semibold">
                    <AlertTriangle className="h-4 w-4" />
                    <span>{preview.conflicts.length} Conflict(s) Detected — Deployment Blocked</span>
                  </div>
                  <ul className="mt-1.5 list-disc pl-4 space-y-1">
                    {preview.conflicts.map((c, idx) => (
                      <li key={idx}>
                        Device <span className="font-mono">{c.device_id}</span> key <span className="font-mono">{c.key}</span> at priority {c.priority}
                      </li>
                    ))}
                  </ul>
                </div>
              )}

              <div>
                <p className="font-semibold mb-2">Configuration Diff vs Defaults</p>
                <DiffViewer entries={preview.changes_sample.filter((e) => e.kind !== 'UNCHANGED')} />
              </div>
            </div>
          )}
        </Card>
      </div>

      {/* Existing Rules */}
      <Card className="p-4">
        <h2 className="text-base font-semibold mb-3">Active Assignment Rules</h2>
        <div className="overflow-x-auto">
          <table className="w-full text-left text-sm">
            <thead className="border-b border-slate-200 dark:border-slate-800 text-slate-500">
              <tr>
                <th className="p-2">Name</th>
                <th className="p-2">Target Scope</th>
                <th className="p-2">Priority</th>
                <th className="p-2">Created By</th>
                <th className="p-2">Action</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-100 dark:divide-slate-800">
              {assignments?.items.map((a) => (
                <tr key={a.id}>
                  <td className="p-2 font-medium">{a.name}</td>
                  <td className="p-2"><Badge>{a.target_type}</Badge></td>
                  <td className="p-2 font-mono">{a.priority}</td>
                  <td className="p-2 text-slate-500">{a.created_by}</td>
                  <td className="p-2"><Button size="sm" variant="outline" onClick={() => {
                    setTargetType(a.target_type);
                    setTargetIds(a.target_ids);
                    setPriority(a.priority);
                    setConfigValues({ ...a.config_values });
                    setSelectedProfileId(a.profile_id || '');
                    setPreview(null);
                    window.scrollTo({ top: 0, behavior: 'smooth' });
                  }}>Gunakan</Button></td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </Card>
    </div>
  );
}

