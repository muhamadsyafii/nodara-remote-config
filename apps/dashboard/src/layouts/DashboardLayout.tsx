import React, { useState } from 'react';
import { Link, NavLink, Outlet, useLocation } from 'react-router-dom';
import {
  Activity,
  Bell,
  ChevronLeft,
  ChevronRight,
  Cpu,
  FileCode2,
  FolderKanban,
  GitBranch,
  History,
  Layers,
  LayoutDashboard,
  LogOut,
  Menu,
  Monitor,
  Moon,
  Radio,
  Rocket,
  Search,
  Settings,
  Shield,
  Sliders,
  Sun,
  Terminal,
  UploadCloud,
  Users,
  X,
} from 'lucide-react';
import { useAuth } from '@/hooks/useAuth';
import { useTheme } from '@/hooks/useTheme';
import { useNotifications } from '@/hooks/useSseEvents';
import { Badge, Button, Input } from '@/components/ui';

interface NavSection {
  label: string;
  items: { to: string; label: string; icon: React.ComponentType<{ className?: string }>; sim?: boolean; alwaysSim?: boolean }[];
}

const NAV_SECTIONS: NavSection[] = [
  {
    label: 'Alur utama',
    items: [
      { to: '/', label: 'Mulai di Sini', icon: LayoutDashboard },
      { to: '/devices', label: 'Player Android', icon: Cpu },
      { to: '/assignments', label: 'Kirim Config', icon: Rocket },
      { to: '/profiles', label: 'Template Config', icon: Layers },
      { to: '/deployments', label: 'Status Pengiriman', icon: History },
    ],
  },
  {
    label: 'Pengaturan config',
    items: [
      { to: '/remote-config', label: 'Daftar Parameter', icon: Sliders },
      { to: '/device-groups', label: 'Grup Player', icon: FolderKanban },
      { to: '/version-history', label: 'Riwayat Versi', icon: GitBranch },
    ],
  },
  {
    label: 'Fitur lain',
    items: [
      { to: '/app-updates', label: 'Application Updates', icon: UploadCloud, sim: true },
      { to: '/remote-commands', label: 'Remote Commands', icon: Terminal, sim: true },
      { to: '/simulator', label: 'Device Simulator', icon: Activity, alwaysSim: true },
      { to: '/mqtt-monitor', label: 'MQTT Monitor', icon: Radio, sim: true },
    ],
  },
  {
    label: 'Administrasi',
    items: [
      { to: '/audit-logs', label: 'Audit Logs', icon: FileCode2 },
      { to: '/users', label: 'User Management', icon: Users },
      { to: '/roles', label: 'Roles & Permissions', icon: Shield },
      { to: '/settings', label: 'Settings', icon: Settings },
      { to: '/system-health', label: 'System Health', icon: Activity },
    ],
  },
];

export function DashboardLayout() {
  const { user, health, logout } = useAuth();
  const { theme, setTheme } = useTheme();
  const { toasts, dismissToast, notifications, unreadCount, markAllRead } = useNotifications();
  const location = useLocation();

  const [collapsed, setCollapsed] = useState(false);
  const [mobileOpen, setMobileOpen] = useState(false);
  const [notifOpen, setNotifOpen] = useState(false);
  const [globalSearch, setGlobalSearch] = useState('');
  const [showMore, setShowMore] = useState<boolean | null>(null);

  const appName = health?.app_name || 'Remote Config Platform';
  const isMock = health?.app_mode === 'mock';
  const mqttConnected = health?.mqtt_status?.toLowerCase() === 'connected';
  const isMainRoute = location.pathname === '/' || location.pathname.startsWith('/devices') ||
    ['/assignments', '/profiles', '/deployments'].includes(location.pathname);
  const moreVisible = showMore ?? !isMainRoute;

  const currentTitle =
    NAV_SECTIONS.flatMap((s) => s.items).find((i) => i.to === location.pathname)?.label ||
    'Dashboard';

  return (
    <div className="flex min-h-screen bg-slate-50 text-slate-900 dark:bg-slate-950 dark:text-slate-100">
      {/* Mobile Overlay */}
      {mobileOpen && (
        <div
          className="fixed inset-0 z-30 bg-black/40 lg:hidden"
          onClick={() => setMobileOpen(false)}
        />
      )}

      {/* Sidebar */}
      <aside
        className={`fixed inset-y-0 left-0 z-40 flex flex-col border-r border-slate-200 bg-white transition-all duration-200 dark:border-slate-800 dark:bg-slate-900 lg:static ${
          collapsed ? 'w-16' : 'w-64'
        } ${mobileOpen ? 'translate-x-0' : '-translate-x-full lg:translate-x-0'}`}
      >
        <div className="flex h-16 items-center justify-between border-b border-slate-200 px-3.5 dark:border-slate-800">
          {!collapsed && (
            <Link to="/" className="flex items-center gap-2.5 font-semibold text-base tracking-tight truncate">
              <div className="flex h-8 w-8 shrink-0 items-center justify-center rounded-md bg-slate-900 text-white dark:bg-sky-600 text-xs font-bold">
                RC
              </div>
              <span className="truncate">{appName}</span>
            </Link>
          )}
          <button
            type="button"
            onClick={() => setCollapsed((c) => !c)}
            className="hidden lg:inline-flex rounded p-1.5 text-slate-500 hover:bg-slate-100 dark:hover:bg-slate-800 cursor-pointer"
            title={collapsed ? 'Expand sidebar' : 'Collapse sidebar'}
          >
            {collapsed ? <ChevronRight className="h-4 w-4" /> : <ChevronLeft className="h-4 w-4" />}
          </button>
          <button
            type="button"
            onClick={() => setMobileOpen(false)}
            className="lg:hidden rounded p-1.5 text-slate-500 hover:bg-slate-100 dark:hover:bg-slate-800"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <nav className="flex-1 overflow-y-auto px-2 py-3 space-y-5">
          {NAV_SECTIONS.map((section, index) => (
            <React.Fragment key={section.label}>
              {index === 1 && (
                <button
                  type="button"
                  onClick={() => setShowMore(!moreVisible)}
                  className="flex w-full items-center justify-between rounded-md px-3 py-2 text-sm text-slate-500 hover:bg-slate-100 dark:hover:bg-slate-800"
                  aria-expanded={moreVisible}
                  title={collapsed ? 'Fitur lainnya' : undefined}
                >
                  <span className="flex items-center gap-2.5"><Settings className="h-4 w-4" />{!collapsed && 'Fitur lainnya'}</span>
                  {!collapsed && <ChevronRight className={`h-4 w-4 transition-transform ${moreVisible ? 'rotate-90' : ''}`} />}
                </button>
              )}
              {(index === 0 || moreVisible) && <div>
              {!collapsed && (
                <p className="px-3 pb-1.5 text-xs font-semibold uppercase tracking-wider text-slate-400">
                  {section.label}
                </p>
              )}
              <div className="space-y-0.5">
                {section.items.filter((item) => item.to !== '/simulator' || isMock).map((item) => {
                  const Icon = item.icon;
                  return (
                    <NavLink
                      key={item.to}
                      to={item.to}
                      end={item.to === '/'}
                      onClick={() => setMobileOpen(false)}
                      title={collapsed ? item.label : undefined}
                      className={({ isActive }) =>
                        `flex items-center justify-between rounded-md px-3 py-2 text-sm font-medium transition-colors ${
                          isActive
                            ? 'bg-slate-100 text-slate-900 dark:bg-slate-800 dark:text-white'
                            : 'text-slate-600 hover:bg-slate-50 hover:text-slate-900 dark:text-slate-400 dark:hover:bg-slate-800/60 dark:hover:text-slate-100'
                        }`
                      }
                    >
                      <span className="flex items-center gap-2.5 truncate">
                        <Icon className="h-4 w-4 shrink-0" />
                        {!collapsed && <span className="truncate">{item.label}</span>}
                      </span>
                      {!collapsed && (item.alwaysSim || (item.sim && isMock)) && (
                        <span className="ml-1 rounded bg-violet-100 px-1.5 py-0.5 text-[10px] font-semibold text-violet-700 dark:bg-violet-950 dark:text-violet-300">
                          SIM
                        </span>
                      )}
                    </NavLink>
                  );
                })}
              </div>
            </div>}
            </React.Fragment>
          ))}
        </nav>

        {!collapsed && (
          <div className="border-t border-slate-200 p-3 dark:border-slate-800">
            <div className="rounded-md bg-slate-50 p-2.5 text-[11px] dark:bg-slate-800/50">
              <div className="flex items-center justify-between font-medium">
                <span>Transport</span>
                <Badge variant={isMock ? 'sim' : mqttConnected ? 'success' : 'warning'}>
                  {isMock ? 'Simulation Mode' : health?.mqtt_status || 'Checking'}
                </Badge>
              </div>
              <p className="mt-1 text-slate-500 dark:text-slate-400">
                {isMock
                  ? 'In-memory store & MockTransport active. No live MQTT/MySQL.'
                  : health?.mqtt_enabled ? 'MQTT broker connection' : 'MQTT disabled'}
              </p>
            </div>
          </div>
        )}
      </aside>

      {/* Main Column */}
      <div className="flex flex-1 flex-col min-w-0">
        {/* Header */}
        <header className="sticky top-0 z-20 flex h-16 items-center justify-between gap-3 border-b border-slate-200 bg-white/95 px-5 backdrop-blur dark:border-slate-800 dark:bg-slate-900/95">
          <div className="flex items-center gap-3 min-w-0">
            <button
              type="button"
              onClick={() => setMobileOpen(true)}
              className="lg:hidden rounded p-1.5 text-slate-500 hover:bg-slate-100 dark:hover:bg-slate-800"
            >
              <Menu className="h-5 w-5" />
            </button>
            <nav aria-label="Breadcrumb" className="flex items-center gap-2 text-sm text-slate-500">
              <Link to="/" className="hover:text-slate-900 dark:hover:text-slate-100">
                Home
              </Link>
              <span>/</span>
              <span className="font-medium text-slate-900 dark:text-slate-100 truncate">
                {currentTitle}
              </span>
            </nav>
          </div>

          <div className="flex items-center gap-2.5">
            {/* Global Search */}
            <div className="relative hidden md:block w-60">
              <Search className="absolute left-3 top-2.5 h-4 w-4 text-slate-400" />
              <Input
                value={globalSearch}
                onChange={(e) => setGlobalSearch(e.target.value)}
                placeholder="Quick search..."
                className="pl-9 h-9 text-sm"
              />
            </div>

            {isMock && (
              <Badge variant="sim" className="hidden sm:inline-flex">
                Mock Mode
              </Badge>
            )}

            {/* Theme Switcher */}
            <div className="flex items-center rounded-md border border-slate-200 p-0.5 dark:border-slate-700">
              <button
                type="button"
                onClick={() => setTheme('light')}
                title="Light mode"
                className={`rounded p-1 cursor-pointer ${theme === 'light' ? 'bg-slate-200 dark:bg-slate-700' : ''}`}
              >
                <Sun className="h-3.5 w-3.5" />
              </button>
              <button
                type="button"
                onClick={() => setTheme('dark')}
                title="Dark mode"
                className={`rounded p-1 cursor-pointer ${theme === 'dark' ? 'bg-slate-200 dark:bg-slate-700' : ''}`}
              >
                <Moon className="h-3.5 w-3.5" />
              </button>
              <button
                type="button"
                onClick={() => setTheme('system')}
                title="System theme"
                className={`rounded p-1 cursor-pointer ${theme === 'system' ? 'bg-slate-200 dark:bg-slate-700' : ''}`}
              >
                <Monitor className="h-3.5 w-3.5" />
              </button>
            </div>

            {/* Notification Center */}
            <div className="relative">
              <Button
                variant="ghost"
                size="sm"
                onClick={() => {
                  setNotifOpen((o) => !o);
                  markAllRead();
                }}
                aria-label="Notifications"
              >
                <Bell className="h-4 w-4" />
                {unreadCount > 0 && (
                  <span className="ml-0.5 rounded-full bg-sky-600 px-1.5 text-[10px] text-white">
                    {unreadCount}
                  </span>
                )}
              </Button>
              {notifOpen && (
                <div className="absolute right-0 mt-2 w-80 rounded-lg border border-slate-200 bg-white p-3 shadow-lg dark:border-slate-800 dark:bg-slate-900 z-50">
                  <div className="flex items-center justify-between pb-2 border-b border-slate-200 dark:border-slate-800">
                    <span className="text-xs font-semibold">Live SSE Events</span>
                    <button
                      type="button"
                      onClick={() => setNotifOpen(false)}
                      className="text-xs text-slate-400 hover:text-slate-600"
                    >
                      Close
                    </button>
                  </div>
                  <div className="mt-2 max-h-64 overflow-y-auto space-y-2">
                    {notifications.length === 0 ? (
                      <p className="text-xs text-slate-500 py-4 text-center">No live events yet.</p>
                    ) : (
                      notifications.map((n) => (
                        <div key={n.id} className="rounded border border-slate-100 p-2 text-xs dark:border-slate-800">
                          <div className="flex items-center justify-between">
                            <span className="font-semibold">{n.event_type}</span>
                            {n.simulated && <Badge variant="sim">SIM</Badge>}
                          </div>
                          <p className="mt-0.5 text-[11px] text-slate-500 break-all">{n.message}</p>
                        </div>
                      ))
                    )}
                  </div>
                </div>
              )}
            </div>

            {/* User Profile */}
            {user && (
              <div className="flex items-center gap-2 border-l border-slate-200 pl-3 dark:border-slate-800">
                <div className="hidden sm:block text-right">
                  <p className="text-sm font-medium leading-none">{user.display_name}</p>
                  <p className="text-xs text-slate-500 mt-1">{user.role}</p>
                </div>
                <Button variant="ghost" size="sm" onClick={() => logout()} title="Sign out">
                  <LogOut className="h-4 w-4" />
                </Button>
              </div>
            )}
          </div>
        </header>

        {/* Page Content */}
        <main className="flex-1 p-4 md:p-6 max-w-[1600px] w-full mx-auto">
          <Outlet context={{ globalSearch }} />
        </main>
      </div>

      {/* Toast Container */}
      <div className="fixed bottom-4 right-4 z-50 space-y-2 max-w-sm">
        {toasts.map((t) => (
          <div
            key={t.id}
            className="flex items-start justify-between gap-3 rounded-lg border border-slate-200 bg-white p-3 shadow-md dark:border-slate-800 dark:bg-slate-900"
          >
            <div>
              <p className="text-xs font-semibold">{t.title}</p>
              {t.description && <p className="text-xs text-slate-500 mt-0.5">{t.description}</p>}
            </div>
            <button
              type="button"
              onClick={() => dismissToast(t.id)}
              className="text-slate-400 hover:text-slate-600 text-xs"
            >
              ✕
            </button>
          </div>
        ))}
      </div>
    </div>
  );
}

