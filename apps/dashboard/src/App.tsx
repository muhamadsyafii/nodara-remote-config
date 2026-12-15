import { BrowserRouter, Navigate, Route, Routes } from 'react-router-dom';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { ThemeProvider } from '@/hooks/useTheme';
import { AuthProvider, useAuth } from '@/hooks/useAuth';
import { NotificationProvider } from '@/hooks/useSseEvents';
import { DashboardLayout } from '@/layouts/DashboardLayout';
import { LoginPage } from '@/pages/LoginPage';
import { OverviewPage } from '@/pages/OverviewPage';
import { DevicesPage } from '@/pages/DevicesPage';
import { DeviceDetailPage } from '@/pages/DeviceDetailPage';
import { DeviceGroupsPage } from '@/pages/DeviceGroupsPage';
import { RemoteConfigPage } from '@/pages/RemoteConfigPage';
import { ProfilesPage } from '@/pages/ProfilesPage';
import { AssignmentsPage } from '@/pages/AssignmentsPage';
import { DeploymentsPage } from '@/pages/DeploymentsPage';
import { VersionHistoryPage } from '@/pages/VersionHistoryPage';
import { AppUpdatesPage } from '@/pages/AppUpdatesPage';
import { RemoteCommandsPage } from '@/pages/RemoteCommandsPage';
import { SimulatorPage } from '@/pages/SimulatorPage';
import { MqttMonitorPage } from '@/pages/MqttMonitorPage';
import { AuditLogsPage } from '@/pages/AuditLogsPage';
import { RolesPage, SettingsPage, SystemHealthPage, UsersPage } from '@/pages/AdminPages';
import { Skeleton } from '@/components/ui';

const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      staleTime: 10_000,
      refetchOnWindowFocus: false,
    },
  },
});

function AppRoutes() {
  const { user, isLoading } = useAuth();

  if (isLoading) {
    return (
      <div className="flex min-h-screen items-center justify-center p-8">
        <div className="w-full max-w-md space-y-3">
          <Skeleton className="h-8 w-48" />
          <Skeleton className="h-32 w-full" />
        </div>
      </div>
    );
  }

  if (!user) {
    return (
      <NotificationProvider enabled={false}>
        <Routes>
          <Route path="*" element={<LoginPage />} />
        </Routes>
      </NotificationProvider>
    );
  }

  return (
    <NotificationProvider enabled={true}>
      <Routes>
        <Route element={<DashboardLayout />}>
          <Route path="/" element={<OverviewPage />} />
          <Route path="/devices" element={<DevicesPage />} />
          <Route path="/devices/:id" element={<DeviceDetailPage />} />
          <Route path="/device-groups" element={<DeviceGroupsPage />} />
          <Route path="/remote-config" element={<RemoteConfigPage />} />
          <Route path="/profiles" element={<ProfilesPage />} />
          <Route path="/assignments" element={<AssignmentsPage />} />
          <Route path="/deployments" element={<DeploymentsPage />} />
          <Route path="/version-history" element={<VersionHistoryPage />} />
          <Route path="/app-updates" element={<AppUpdatesPage />} />
          <Route path="/remote-commands" element={<RemoteCommandsPage />} />
          <Route path="/simulator" element={<SimulatorPage />} />
          <Route path="/mqtt-monitor" element={<MqttMonitorPage />} />
          <Route path="/audit-logs" element={<AuditLogsPage />} />
          <Route path="/users" element={<UsersPage />} />
          <Route path="/roles" element={<RolesPage />} />
          <Route path="/settings" element={<SettingsPage />} />
          <Route path="/system-health" element={<SystemHealthPage />} />
          <Route path="*" element={<Navigate to="/" replace />} />
        </Route>
      </Routes>
    </NotificationProvider>
  );
}

export function App() {
  return (
    <QueryClientProvider client={queryClient}>
      <ThemeProvider>
        <AuthProvider>
          <BrowserRouter>
            <AppRoutes />
          </BrowserRouter>
        </AuthProvider>
      </ThemeProvider>
    </QueryClientProvider>
  );
}

export default App;

