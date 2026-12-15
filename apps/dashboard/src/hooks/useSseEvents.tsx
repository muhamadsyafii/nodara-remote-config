import React, { createContext, useContext, useEffect, useState } from 'react';
import { useQueryClient } from '@tanstack/react-query';

export interface ToastItem {
  id: string;
  title: string;
  description?: string;
  variant?: 'default' | 'success' | 'error' | 'warning';
}

export interface NotificationItem {
  id: string;
  event_type: string;
  message: string;
  simulated: boolean;
  timestamp: string;
  read: boolean;
}

interface NotificationContextValue {
  toasts: ToastItem[];
  notifications: NotificationItem[];
  unreadCount: number;
  addToast: (toast: Omit<ToastItem, 'id'>) => void;
  dismissToast: (id: string) => void;
  markAllRead: () => void;
}

const NotificationContext = createContext<NotificationContextValue | null>(null);

export function NotificationProvider({
  children,
  enabled,
}: {
  children: React.ReactNode;
  enabled: boolean;
}) {
  const qc = useQueryClient();
  const [toasts, setToasts] = useState<ToastItem[]>([]);
  const [notifications, setNotifications] = useState<NotificationItem[]>([]);

  const addToast = (toast: Omit<ToastItem, 'id'>) => {
    const id = `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
    setToasts((prev) => [...prev.slice(-4), { ...toast, id }]);
    setTimeout(() => {
      setToasts((prev) => prev.filter((t) => t.id !== id));
    }, 4500);
  };

  const dismissToast = (id: string) => {
    setToasts((prev) => prev.filter((t) => t.id !== id));
  };

  const markAllRead = () => {
    setNotifications((prev) => prev.map((n) => ({ ...n, read: true })));
  };

  useEffect(() => {
    if (!enabled) return;
    const es = new EventSource('/api/v1/events', { withCredentials: true });

    const handleEvent = (e: MessageEvent) => {
      try {
        const parsed = JSON.parse(e.data);
        const item: NotificationItem = {
          id: `${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
          event_type: parsed.event_type || e.type,
          message: JSON.stringify(parsed.data),
          simulated: Boolean(parsed.simulated),
          timestamp: parsed.timestamp || new Date().toISOString(),
          read: false,
        };
        setNotifications((prev) => [item, ...prev].slice(0, 50));

        // Invalidate relevant queries on live SSE updates
        qc.invalidateQueries({ queryKey: ['overview'] });
        qc.invalidateQueries({ queryKey: ['devices'] });
        qc.invalidateQueries({ queryKey: ['device-detail'] });
        qc.invalidateQueries({ queryKey: ['deployments'] });
        qc.invalidateQueries({ queryKey: ['deployment-detail'] });
        qc.invalidateQueries({ queryKey: ['mqtt-monitor'] });
      } catch {
        // Ignore keep-alive or non-json frames
      }
    };

    es.addEventListener('deployment.created', handleEvent);
    es.addEventListener('device.ack', handleEvent);
    es.addEventListener('device.mqtt_status', handleEvent);
    es.addEventListener('simulator.event', handleEvent);
    es.addEventListener('simulator.devices_generated', handleEvent);

    return () => {
      es.close();
    };
  }, [enabled, qc]);

  const unreadCount = notifications.filter((n) => !n.read).length;

  return (
    <NotificationContext.Provider
      value={{ toasts, notifications, unreadCount, addToast, dismissToast, markAllRead }}
    >
      {children}
    </NotificationContext.Provider>
  );
}

export function useNotifications() {
  const ctx = useContext(NotificationContext);
  if (!ctx) throw new Error('useNotifications must be used inside NotificationProvider');
  return ctx;
}

