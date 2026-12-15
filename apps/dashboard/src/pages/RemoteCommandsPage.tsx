import { useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Terminal } from 'lucide-react';
import { api } from '@/services/api';
import type { Device, PaginatedResponse, RemoteCommand } from '@/types/api';
import { Badge, Button, Card, ErrorState, Select, Skeleton, statusVariant } from '@/components/ui';
import { ConfirmDialog } from '@/components/ConfirmDialog';
import { useNotifications } from '@/hooks/useSseEvents';

export function RemoteCommandsPage() {
  const qc = useQueryClient();
  const { addToast } = useNotifications();
  const [deviceId, setDeviceId] = useState('mock-device-001');
  const [commandType, setCommandType] = useState('REFRESH_CONFIGURATION');
  const [confirmOpen, setConfirmOpen] = useState(false);

  const { data: devices } = useQuery({
    queryKey: ['devices', 'cmd'],
    queryFn: () => api.get<PaginatedResponse<Device>>('/devices?page=1&page_size=100'),
  });

  const { data: commands, isLoading, error, refetch } = useQuery({
    queryKey: ['commands'],
    queryFn: () => api.get<PaginatedResponse<RemoteCommand>>('/commands?page=1&page_size=50'),
  });

  const execMutation = useMutation({
    mutationFn: () =>
      api.post<RemoteCommand>('/commands', {
        command_type: commandType,
        target_device_id: deviceId,
        ttl_seconds: 60,
      }),
    onSuccess: (cmd) => {
      addToast({ title: 'Command executed (Simulated)', description: `${cmd.command_type} -> ${cmd.target_device_id}` });
      setConfirmOpen(false);
      qc.invalidateQueries({ queryKey: ['commands'] });
      qc.invalidateQueries({ queryKey: ['mqtt-monitor'] });
    },
    onError: (err) => {
      addToast({ title: 'Command failed', description: (err as Error).message, variant: 'error' });
      setConfirmOpen(false);
    },
  });

  const handleDispatch = () => {
    if (commandType === 'RESTART_APPLICATION') {
      setConfirmOpen(true);
    } else {
      execMutation.mutate();
    }
  };

  if (isLoading) return <Skeleton className="h-64" />;
  if (error) return <ErrorState message={(error as Error).message} onRetry={() => refetch()} />;

  return (
    <div className="space-y-4">
      <div>
        <div className="flex items-center gap-2">
          <h1 className="text-2xl font-semibold tracking-tight">Remote Commands</h1>
          <Badge variant="sim">Simulation Mode</Badge>
        </div>
        <p className="text-sm text-slate-500 mt-0.5">
          One-time non-retained commands separated from Remote Configuration. Executed via MockTransport.
        </p>
      </div>

      <Card className="p-4">
        <div className="flex flex-wrap items-end gap-3">
          <div className="flex-1 min-w-[200px]">
            <label className="block text-xs font-medium mb-1">Target Device</label>
            <Select className="w-full" value={deviceId} onChange={(e) => setDeviceId(e.target.value)}>
              {devices?.items.map((d) => (
                <option key={d.device_id} value={d.device_id}>
                  {d.name} ({d.device_id})
                </option>
              ))}
            </Select>
          </div>
          <div className="flex-1 min-w-[200px]">
            <label className="block text-xs font-medium mb-1">Command</label>
            <Select className="w-full" value={commandType} onChange={(e) => setCommandType(e.target.value)}>
              <option value="REFRESH_CONFIGURATION">Refresh Configuration</option>
              <option value="REQUEST_DEVICE_INFO">Request Device Info</option>
              <option value="REQUEST_DIAGNOSTIC_INFO">Request Diagnostic Info</option>
              <option value="RESTART_APPLICATION">Restart Application (High Risk)</option>
            </Select>
          </div>
          <Button onClick={handleDispatch} disabled={execMutation.isPending}>
            <Terminal className="h-4 w-4" /> Execute Command
          </Button>
        </div>
      </Card>

      <Card className="overflow-hidden">
        <div className="overflow-x-auto">
          <table className="w-full text-left text-sm">
            <thead className="border-b border-slate-200 bg-slate-50 text-slate-500 dark:border-slate-800 dark:bg-slate-900/60">
              <tr>
                <th className="p-3">Command</th>
                <th className="p-3">Target Device</th>
                <th className="p-3">Status</th>
                <th className="p-3">Result</th>
                <th className="p-3">Requested By</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-100 dark:divide-slate-800">
              {commands?.items.map((cmd) => (
                <tr key={cmd.id}>
                  <td className="p-3 font-mono font-medium">
                    {cmd.command_type} {cmd.simulated && <Badge variant="sim" className="ml-1">SIM</Badge>}
                  </td>
                  <td className="p-3 font-mono">{cmd.target_device_id}</td>
                  <td className="p-3"><Badge variant={statusVariant(cmd.status)}>{cmd.status}</Badge></td>
                  <td className="p-3 text-slate-500">{cmd.result_message || '—'}</td>
                  <td className="p-3">{cmd.requested_by}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </Card>

      <ConfirmDialog
        open={confirmOpen}
        onClose={() => setConfirmOpen(false)}
        onConfirm={() => execMutation.mutate()}
        title="Confirm High-Risk Command"
        description={`Are you sure you want to send RESTART_APPLICATION to '${deviceId}'?`}
        confirmLabel="Execute Restart"
        destructive
        loading={execMutation.isPending}
      />
    </div>
  );
}

