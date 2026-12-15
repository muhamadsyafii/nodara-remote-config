import { useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Activity, Cpu } from 'lucide-react';
import { api } from '@/services/api';
import type { Device, PaginatedResponse } from '@/types/api';
import { Badge, Button, Card, Input, Select, statusVariant } from '@/components/ui';
import { useNotifications } from '@/hooks/useSseEvents';

const SIM_ACTIONS = [
  'ONLINE',
  'OFFLINE',
  'RECONNECT',
  'CONFIG_RECEIVED',
  'CONFIG_APPLIED',
  'CONFIG_FAILED',
  'DELAYED_ACK',
  'DUPLICATE_ACK',
  'OUTDATED_CONFIG',
  'INCOMPATIBLE_APP_VERSION',
  'NETWORK_INTERRUPTION',
  'DEVICE_RESTART',
  'CHECKSUM_MISMATCH',
] as const;

export function SimulatorPage() {
  const qc = useQueryClient();
  const { addToast } = useNotifications();
  const [selectedDeviceId, setSelectedDeviceId] = useState('mock-device-002');
  const [delayMs, setDelayMs] = useState(250);
  const [failureRate, setFailureRate] = useState(0);

  const { data: devices } = useQuery({
    queryKey: ['devices', 'sim'],
    queryFn: () => api.get<PaginatedResponse<Device>>('/devices?page=1&page_size=100'),
  });

  const { data: simSettings } = useQuery({
    queryKey: ['simulator-settings'],
    queryFn: () => api.get<{ response_delay_ms: number; failure_rate: number; auto_ack_enabled: boolean }>('/simulator/settings'),
  });

  const generateMutation = useMutation({
    mutationFn: (count: number) => api.post<Device[]>('/simulator/generate', { count }),
    onSuccess: (created) => {
      addToast({ title: 'Virtual devices generated', description: `${created.length} simulated device(s) added` });
      qc.invalidateQueries({ queryKey: ['devices'] });
      qc.invalidateQueries({ queryKey: ['overview'] });
    },
    onError: (err) => addToast({ title: 'Generation failed', description: (err as Error).message, variant: 'error' }),
  });

  const eventMutation = useMutation({
    mutationFn: (action: string) =>
      api.post<{ device_id: string; action: string; message: string }>('/simulator/event', {
        device_id: selectedDeviceId,
        action,
      }),
    onSuccess: (res) => {
      addToast({ title: `Simulated: ${res.action}`, description: `${res.device_id} — ${res.message}` });
      qc.invalidateQueries({ queryKey: ['devices'] });
      qc.invalidateQueries({ queryKey: ['deployments'] });
      qc.invalidateQueries({ queryKey: ['mqtt-monitor'] });
      qc.invalidateQueries({ queryKey: ['overview'] });
    },
    onError: (err) => addToast({ title: 'Simulation failed', description: (err as Error).message, variant: 'error' }),
  });

  const saveSettingsMutation = useMutation({
    mutationFn: () =>
      api.put('/simulator/settings', {
        response_delay_ms: delayMs,
        failure_rate: failureRate,
        auto_ack_enabled: true,
      }),
    onSuccess: () => {
      addToast({ title: 'Simulator settings updated' });
      qc.invalidateQueries({ queryKey: ['simulator-settings'] });
    },
  });

  return (
    <div className="space-y-6">
      <div>
        <div className="flex items-center gap-2">
          <h1 className="text-2xl font-semibold tracking-tight">Virtual Device Simulator</h1>
          <Badge variant="sim">Simulation Mode Only</Badge>
        </div>
        <p className="text-sm text-slate-500 mt-0.5">
          Test fleet scaling, acknowledgments, offline reconnect, and edge cases without physical Android hardware or MQTT broker.
        </p>
      </div>

      <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
        {/* Generate Virtual Devices */}
        <Card className="p-4 space-y-3">
          <div className="flex items-center gap-2 text-base font-semibold">
            <Cpu className="h-4 w-4" />
            <span>Generate Virtual Android Devices</span>
          </div>
          <p className="text-sm text-slate-500 mt-0.5">
            Creates isolated virtual devices labeled <span className="font-mono">is_simulated: true</span>.
          </p>
          <div className="flex flex-wrap gap-2">
            {[1, 10, 100, 1000].map((n) => (
              <Button
                key={n}
                variant="outline"
                size="sm"
                disabled={generateMutation.isPending}
                onClick={() => generateMutation.mutate(n)}
              >
                + Generate {n} Device{n > 1 ? 's' : ''}
              </Button>
            ))}
          </div>
        </Card>

        {/* Delay & Failure Rate */}
        <Card className="p-4 space-y-3">
          <h2 className="text-base font-semibold">Simulator Timing &amp; Failure Injection</h2>
          <div className="grid grid-cols-2 gap-3 text-xs">
            <div>
              <label className="block font-medium mb-1">Response Delay (ms)</label>
              <Input
                type="number"
                value={delayMs}
                onChange={(e) => setDelayMs(Number(e.target.value))}
                placeholder={String(simSettings?.response_delay_ms ?? 250)}
              />
            </div>
            <div>
              <label className="block font-medium mb-1">Failure Rate (0.0 – 1.0)</label>
              <Input
                type="number"
                step="0.05"
                min="0"
                max="1"
                value={failureRate}
                onChange={(e) => setFailureRate(Number(e.target.value))}
              />
            </div>
          </div>
          <Button size="sm" variant="secondary" onClick={() => saveSettingsMutation.mutate()}>
            Apply Simulator Settings
          </Button>
        </Card>
      </div>

      {/* Trigger Simulation Events */}
      <Card className="p-4 space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex items-center gap-2 text-base font-semibold">
            <Activity className="h-4 w-4" />
            <span>Trigger Device Lifecycle &amp; Edge-Case Events</span>
          </div>
          <div className="w-72">
            <Select className="w-full" value={selectedDeviceId} onChange={(e) => setSelectedDeviceId(e.target.value)}>
              {devices?.items.map((d) => (
                <option key={d.device_id} value={d.device_id}>
                  {d.name} ({d.device_id}) — {d.connection_status}
                </option>
              ))}
            </Select>
          </div>
        </div>

        <div className="grid grid-cols-2 gap-2 sm:grid-cols-3 lg:grid-cols-4">
          {SIM_ACTIONS.map((action) => (
            <Button
              key={action}
              variant="outline"
              size="sm"
              className="justify-start font-mono text-[11px]"
              disabled={eventMutation.isPending}
              onClick={() => eventMutation.mutate(action)}
            >
              {action}
            </Button>
          ))}
        </div>

        {devices?.items.find((d) => d.device_id === selectedDeviceId) && (
          <div className="rounded border border-slate-200 p-3 text-xs flex flex-wrap items-center justify-between gap-2 dark:border-slate-800">
            <span>
              Selected: <strong className="font-mono">{selectedDeviceId}</strong>
            </span>
            <div className="flex items-center gap-2">
              <Badge variant={statusVariant(devices.items.find((d) => d.device_id === selectedDeviceId)!.connection_status)}>
                {devices.items.find((d) => d.device_id === selectedDeviceId)!.connection_status}
              </Badge>
              <Badge variant={statusVariant(devices.items.find((d) => d.device_id === selectedDeviceId)!.sync_status)}>
                {devices.items.find((d) => d.device_id === selectedDeviceId)!.sync_status}
              </Badge>
              <span className="font-mono">
                desired v{devices.items.find((d) => d.device_id === selectedDeviceId)!.desired_version} / reported v
                {devices.items.find((d) => d.device_id === selectedDeviceId)!.reported_version}
              </span>
            </div>
          </div>
        )}
      </Card>
    </div>
  );
}

