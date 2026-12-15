import React, { useState } from 'react';
import { useAuth } from '@/hooks/useAuth';
import { Badge, Button, Card, Input } from '@/components/ui';
import { Lock } from 'lucide-react';

export function LoginPage() {
  const { login, health } = useAuth();
  const [email, setEmail] = useState('');
  const [password, setPassword] = useState('');
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    setLoading(true);
    try {
      await login(email, password);
    } catch (err) {
      setError((err as Error).message || 'Authentication failed');
    } finally {
      setLoading(false);
    }
  };

  const fillDemo = (demoEmail: string, demoPass: string) => {
    setEmail(demoEmail);
    setPassword(demoPass);
  };

  return (
    <div className="flex min-h-screen items-center justify-center bg-slate-50 px-4 dark:bg-slate-950">
      <Card className="w-full max-w-md p-6">
        <div className="flex items-center justify-between mb-6">
          <div className="flex items-center gap-2.5">
            <div className="flex h-9 w-9 items-center justify-center rounded-lg bg-slate-900 text-white dark:bg-sky-600">
              <Lock className="h-4 w-4" />
            </div>
            <div>
              <h1 className="text-base font-semibold">{health?.app_name || 'Remote Config Platform'}</h1>
              <p className="text-sm text-slate-500 mt-0.5">Android Fleet &amp; Configuration Console</p>
            </div>
          </div>
          {health?.app_mode === 'mock' && <Badge variant="sim">Mock Mode</Badge>}
        </div>

        <form onSubmit={handleSubmit} className="space-y-4">
          <div>
            <label className="block text-xs font-medium mb-1">Administrator Email</label>
            <Input
              type="email"
              required
              value={email}
              onChange={(e) => setEmail(e.target.value)}
              placeholder="admin@fleet.local"
            />
          </div>
          <div>
            <label className="block text-xs font-medium mb-1">Password</label>
            <Input
              type="password"
              required
              value={password}
              onChange={(e) => setPassword(e.target.value)}
              placeholder="Enter password"
            />
          </div>

          {error && (
            <div className="rounded-md border border-rose-200 bg-rose-50 px-3 py-2 text-xs text-rose-700 dark:border-rose-900 dark:bg-rose-950/30 dark:text-rose-300">
              {error}
            </div>
          )}

          <Button type="submit" className="w-full" disabled={loading}>
            {loading ? 'Signing in...' : 'Sign In'}
          </Button>
        </form>

        {health?.mock_auth_enabled && (
          <div className="mt-6 border-t border-slate-200 pt-4 dark:border-slate-800">
            <p className="text-[11px] font-medium text-slate-500 mb-2">
              Development Quick-Fill Accounts (disabled in production):
            </p>
            <div className="grid grid-cols-2 gap-2">
              <Button
                type="button"
                variant="outline"
                size="sm"
                onClick={() =>
                  fillDemo(
                    'admin@fleet.local',
                    health.app_mode === 'mock' ? 'MockAdmin#2026!' : 'ChangeMeAdmin#2026!'
                  )
                }
              >
                Admin
              </Button>
              <Button
                type="button"
                variant="outline"
                size="sm"
                onClick={() =>
                  fillDemo(
                    'operator@fleet.local',
                    health.app_mode === 'mock' ? 'MockOperator#2026!' : 'ChangeMeAdmin#2026!'
                  )
                }
              >
                Operator
              </Button>
              <Button
                type="button"
                variant="outline"
                size="sm"
                onClick={() =>
                  fillDemo(
                    'viewer@fleet.local',
                    health.app_mode === 'mock' ? 'MockViewer#2026!' : 'ChangeMeAdmin#2026!'
                  )
                }
              >
                Viewer
              </Button>
              <Button
                type="button"
                variant="outline"
                size="sm"
                onClick={() =>
                  fillDemo(
                    'superadmin@fleet.local',
                    health.app_mode === 'mock' ? 'MockAdmin#2026!' : 'ChangeMeAdmin#2026!'
                  )
                }
              >
                Super Admin
              </Button>
            </div>
          </div>
        )}
      </Card>
    </div>
  );
}

