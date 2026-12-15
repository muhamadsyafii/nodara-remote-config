import React, { createContext, useContext } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { api } from '@/services/api';
import type { SystemHealth, UserPublic } from '@/types/api';

interface AuthContextValue {
  user: UserPublic | null;
  isLoading: boolean;
  health: SystemHealth | null;
  login: (email: string, password: string) => Promise<void>;
  logout: () => Promise<void>;
  hasPermission: (perm: string) => boolean;
}

const AuthContext = createContext<AuthContextValue | null>(null);

export function AuthProvider({ children }: { children: React.ReactNode }) {
  const qc = useQueryClient();

  const { data: health } = useQuery({
    queryKey: ['system-health'],
    queryFn: () => api.get<SystemHealth>('/system/health'),
    retry: false,
    refetchInterval: 10000,
  });

  const { data: user, isLoading } = useQuery({
    queryKey: ['auth-me'],
    queryFn: () => api.get<UserPublic>('/auth/me'),
    retry: false,
  });

  const login = async (email: string, password: string) => {
    await api.post('/auth/login', { email, password });
    await qc.invalidateQueries({ queryKey: ['auth-me'] });
  };

  const logout = async () => {
    await api.post('/auth/logout');
    qc.setQueryData(['auth-me'], null);
    qc.clear();
  };

  const hasPermission = (perm: string) => {
    if (!user) return false;
    return user.permissions.includes(perm);
  };

  return (
    <AuthContext.Provider
      value={{
        user: user ?? null,
        isLoading,
        health: health ?? null,
        login,
        logout,
        hasPermission,
      }}
    >
      {children}
    </AuthContext.Provider>
  );
}

export function useAuth() {
  const ctx = useContext(AuthContext);
  if (!ctx) throw new Error('useAuth must be used inside AuthProvider');
  return ctx;
}

