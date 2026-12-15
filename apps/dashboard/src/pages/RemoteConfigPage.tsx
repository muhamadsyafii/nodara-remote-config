import { useState } from 'react';
import { Link } from 'react-router-dom';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Plus, Lock, Edit2 } from 'lucide-react';
import { api } from '@/services/api';
import type { ConfigDataType, ConfigDefinition, PaginatedResponse, RiskLevel } from '@/types/api';
import { Badge, Button, Card, ErrorState, Input, Modal, Select, Skeleton, Switch, statusVariant } from '@/components/ui';
import { JsonEditor } from '@/components/JsonEditor';
import { useNotifications } from '@/hooks/useSseEvents';

export function RemoteConfigPage() {
  const qc = useQueryClient();
  const { addToast } = useNotifications();
  const [search, setSearch] = useState('');
  const [createOpen, setCreateOpen] = useState(false);
  const [editing, setEditing] = useState<ConfigDefinition | null>(null);
  const [editValue, setEditValue] = useState<unknown>(null);
  const [jsonValid, setJsonValid] = useState(true);

  const [newForm, setNewForm] = useState({
    key: '',
    display_name: '',
    description: '',
    category: 'Feature Flags',
    data_type: 'BOOLEAN' as ConfigDataType,
    default_value: 'false',
    risk_level: 'LOW' as RiskLevel,
    requires_restart: false,
    is_sensitive: false,
  });

  const { data, isLoading, error, refetch } = useQuery({
    queryKey: ['configurations', search],
    queryFn: () =>
      api.get<PaginatedResponse<ConfigDefinition>>(
        `/configurations?page=1&page_size=100${search ? `&search=${encodeURIComponent(search)}` : ''}`
      ),
  });

  const createMutation = useMutation({
    mutationFn: () => {
      let parsedDefault: unknown = newForm.is_sensitive ? '[PROTECTED_CREDENTIAL_REF:unset]' : newForm.default_value;
      if (!newForm.is_sensitive) {
        if (newForm.data_type === 'BOOLEAN') parsedDefault = newForm.default_value === 'true';
        else if (newForm.data_type === 'INTEGER') parsedDefault = parseInt(newForm.default_value, 10);
        else if (newForm.data_type === 'DECIMAL') parsedDefault = parseFloat(newForm.default_value);
        else if (newForm.data_type === 'JSON_OBJECT' || newForm.data_type === 'JSON_ARRAY') {
          parsedDefault = JSON.parse(newForm.default_value);
        }
      }
      return api.post<ConfigDefinition>('/configurations', {
        ...newForm,
        default_value: parsedDefault,
      });
    },
    onSuccess: (created) => {
      addToast({ title: 'Parameter created', description: created.key });
      setCreateOpen(false);
      qc.invalidateQueries({ queryKey: ['configurations'] });
    },
    onError: (err) => addToast({ title: 'Validation error', description: (err as Error).message, variant: 'error' }),
  });

  const updateMutation = useMutation({
    mutationFn: () => {
      if (!editing) throw new Error('No parameter selected');
      return api.put<ConfigDefinition>(`/configurations/${editing.id}`, {
        default_value: editValue,
      });
    },
    onSuccess: (updated) => {
      addToast({ title: 'Parameter updated', description: `${updated.key} (v${updated.version})` });
      setEditing(null);
      qc.invalidateQueries({ queryKey: ['configurations'] });
    },
    onError: (err) => addToast({ title: 'Update failed', description: (err as Error).message, variant: 'error' }),
  });

  const openEdit = (def: ConfigDefinition) => {
    setEditing(def);
    setEditValue(def.default_value);
    setJsonValid(true);
  };

  if (isLoading) return <Skeleton className="h-96" />;
  if (error) return <ErrorState message={(error as Error).message} onRetry={() => refetch()} />;

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-2xl font-semibold tracking-tight">Daftar Parameter Config</h1>
          <p className="text-sm text-slate-500 mt-0.5">
            Daftarkan nama key dan tipe nilainya sekali di sini. Menambah parameter belum mengirim perubahan ke player.
          </p>
        </div>
        <Button size="sm" onClick={() => setCreateOpen(true)}>
          <Plus className="h-4 w-4" /> Add Parameter
        </Button>
      </div>

      <Card className="p-4 border-sky-200 dark:border-sky-900">
        <p className="text-sm font-semibold">Setelah menambah parameter, bagaimana mengirimnya?</p>
        <p className="mt-1 text-sm text-slate-600 dark:text-slate-300">
          Buka <Link to="/assignments" className="font-semibold text-sky-600 hover:underline dark:text-sky-400">Kirim Config</Link>,
          pilih player tujuan, isi JSON dengan key tersebut, lalu klik <strong>Kirim ke Player</strong>.
          Nilai awal di halaman ini hanya dipakai sebagai default.
        </p>
      </Card>

      <Card className="p-3">
        <Input
          placeholder="Filter by key, display name, or category..."
          value={search}
          onChange={(e) => setSearch(e.target.value)}
        />
      </Card>

      <Card className="overflow-hidden">
        <div className="overflow-x-auto">
          <table className="w-full text-left text-sm">
            <thead className="border-b border-slate-200 bg-slate-50 text-slate-500 dark:border-slate-800 dark:bg-slate-900/60">
              <tr>
                <th className="p-3 font-medium">Key &amp; Name</th>
                <th className="p-3 font-medium">Category</th>
                <th className="p-3 font-medium">Type</th>
                <th className="p-3 font-medium">Default Value</th>
                <th className="p-3 font-medium">Risk</th>
                <th className="p-3 font-medium">Version</th>
                <th className="p-3 font-medium text-right">Action</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-100 dark:divide-slate-800">
              {data?.items.map((def) => (
                <tr key={def.id} className="hover:bg-slate-50/70 dark:hover:bg-slate-800/40">
                  <td className="p-3">
                    <div className="flex items-center gap-1.5 font-mono font-semibold">
                      <span>{def.key}</span>
                      {def.is_sensitive && (
                        <span title="Protected Credential Reference">
                          <Lock className="h-3.5 w-3.5 text-amber-500" />
                        </span>
                      )}
                    </div>
                    <div className="text-slate-600 dark:text-slate-300 mt-0.5">{def.display_name}</div>
                    <div className="text-[11px] text-slate-400 max-w-md truncate">{def.description}</div>
                  </td>
                  <td className="p-3">{def.category}</td>
                  <td className="p-3"><Badge>{def.data_type}</Badge></td>
                  <td className="p-3 font-mono max-w-xs truncate">
                    {def.is_sensitive ? '[PROTECTED_CREDENTIAL_REF]' : JSON.stringify(def.default_value)}
                  </td>
                  <td className="p-3">
                    <Badge variant={statusVariant(def.risk_level)}>{def.risk_level}</Badge>
                  </td>
                  <td className="p-3 font-mono">v{def.version}</td>
                  <td className="p-3 text-right">
                    <Button
                      variant="outline"
                      size="sm"
                      disabled={def.is_sensitive}
                      onClick={() => openEdit(def)}
                      title={def.is_sensitive ? 'Protected credentials cannot be edited via normal config API' : 'Edit value'}
                    >
                      <Edit2 className="h-3.5 w-3.5" /> Edit
                    </Button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </Card>

      {/* Edit Modal */}
      <Modal
        open={Boolean(editing)}
        onClose={() => setEditing(null)}
        title={`Edit ${editing?.key ?? ''}`}
        maxWidth="max-w-xl"
      >
        {editing && (
          <div className="space-y-4">
            <p className="text-sm text-slate-500 mt-0.5">{editing.description}</p>
            {editing.data_type === 'BOOLEAN' ? (
              <div className="flex items-center gap-3">
                <Switch
                  checked={Boolean(editValue)}
                  onChange={(v) => setEditValue(v)}
                  label={editing.key}
                />
                <span className="text-xs font-mono">{String(Boolean(editValue))}</span>
              </div>
            ) : editing.data_type === 'INTEGER' || editing.data_type === 'DECIMAL' ? (
              <Input
                type="number"
                value={String(editValue ?? '')}
                onChange={(e) => setEditValue(Number(e.target.value))}
              />
            ) : editing.data_type === 'JSON_OBJECT' || editing.data_type === 'JSON_ARRAY' ? (
              <JsonEditor
                value={editValue}
                onChange={(parsed, valid) => {
                  setJsonValid(valid);
                  if (valid) setEditValue(parsed);
                }}
              />
            ) : (
              <Input
                value={String(editValue ?? '')}
                onChange={(e) => setEditValue(e.target.value)}
              />
            )}

            <div className="flex justify-end gap-2">
              <Button variant="outline" onClick={() => setEditing(null)}>Cancel</Button>
              <Button
                disabled={!jsonValid || updateMutation.isPending}
                onClick={() => updateMutation.mutate()}
              >
                {updateMutation.isPending ? 'Saving...' : 'Save Changes'}
              </Button>
            </div>
          </div>
        )}
      </Modal>

      {/* Create Modal */}
      <Modal open={createOpen} onClose={() => setCreateOpen(false)} title="Create Configuration Parameter">
        <form
          onSubmit={(e) => {
            e.preventDefault();
            createMutation.mutate();
          }}
          className="space-y-3"
        >
          <div className="grid grid-cols-2 gap-3">
            <div>
              <label className="block text-xs font-medium mb-1">Key</label>
              <Input required value={newForm.key} onChange={(e) => setNewForm({ ...newForm, key: e.target.value })} placeholder="is_kiosk_mode" />
            </div>
            <div>
              <label className="block text-xs font-medium mb-1">Display Name</label>
              <Input required value={newForm.display_name} onChange={(e) => setNewForm({ ...newForm, display_name: e.target.value })} placeholder="Kiosk Lock Mode" />
            </div>
            <div>
              <label className="block text-xs font-medium mb-1">Category</label>
              <Input required value={newForm.category} onChange={(e) => setNewForm({ ...newForm, category: e.target.value })} />
            </div>
            <div>
              <label className="block text-xs font-medium mb-1">Data Type</label>
              <Select className="w-full" value={newForm.data_type} onChange={(e) => setNewForm({ ...newForm, data_type: e.target.value as ConfigDataType })}>
                <option value="BOOLEAN">Boolean</option>
                <option value="INTEGER">Integer</option>
                <option value="DECIMAL">Decimal</option>
                <option value="STRING">String</option>
                <option value="URL">URL</option>
                <option value="JSON_OBJECT">JSON Object</option>
                <option value="JSON_ARRAY">JSON Array</option>
                <option value="ENUM">Enum</option>
              </Select>
            </div>
            <div>
              <label className="block text-xs font-medium mb-1">Default Value</label>
              <Input required={!newForm.is_sensitive} disabled={newForm.is_sensitive} value={newForm.is_sensitive ? 'Isi lewat Profile atau Assignment' : newForm.default_value} onChange={(e) => setNewForm({ ...newForm, default_value: e.target.value })} />
            </div>
            <div>
              <label className="block text-xs font-medium mb-1">Risk Level</label>
              <Select className="w-full" value={newForm.risk_level} onChange={(e) => setNewForm({ ...newForm, risk_level: e.target.value as RiskLevel })}>
                <option value="LOW">Low</option>
                <option value="MEDIUM">Medium</option>
                <option value="HIGH">High</option>
                <option value="CRITICAL">Critical</option>
              </Select>
            </div>
          </div>
          <label className="flex items-center gap-2 text-sm">
            <input type="checkbox" checked={newForm.is_sensitive} onChange={(e) => setNewForm({ ...newForm, is_sensitive: e.target.checked })} />
            Nilai rahasia (disimpan terenkripsi; isi nilainya lewat Profile atau Assignment)
          </label>
          <div>
            <label className="block text-xs font-medium mb-1">Description</label>
            <Input required value={newForm.description} onChange={(e) => setNewForm({ ...newForm, description: e.target.value })} />
          </div>
          <div className="flex justify-end gap-2 pt-2">
            <Button type="button" variant="outline" onClick={() => setCreateOpen(false)}>Cancel</Button>
            <Button type="submit" disabled={createMutation.isPending}>Create</Button>
          </div>
        </form>
      </Modal>
    </div>
  );
}

