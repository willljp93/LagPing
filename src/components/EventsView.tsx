import { useState } from 'react';
import { CheckCheck, Trash2 } from 'lucide-react';
import { EventSeverity, NetworkEvent } from '../types/app';
import { formatDateTime, formatMs } from '../services/backend';
import { SeverityTextIndicator } from './FluentBits';

interface EventsViewProps {
  events: NetworkEvent[];
  onMarkAllRead: () => void;
  onClearEvents: () => void;
  onSelectDevice: (deviceId: string) => void;
}

export function EventsView({
  events,
  onMarkAllRead,
  onClearEvents,
  onSelectDevice,
}: EventsViewProps) {
  const [severityFilter, setSeverityFilter] = useState<'all' | EventSeverity>('all');

  const filtered =
    severityFilter === 'all'
      ? events
      : events.filter((e) => e.severity === severityFilter);

  const unreadCount = events.filter((e) => !e.read).length;

  return (
    <div className="space-y-4 animate-np-in">
      <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3">
        <div className="flex flex-wrap items-center gap-2">
          {(
            [
              { id: 'all', label: 'Todos' },
              { id: 'critical', label: 'Críticos' },
              { id: 'warning', label: 'Advertencias' },
              { id: 'recovery', label: 'Recuperados' },
              { id: 'info', label: 'Sistema' },
            ] as const
          ).map((item) => {
            const active = severityFilter === item.id;
            return (
              <button
                key={item.id}
                type="button"
                onClick={() => setSeverityFilter(item.id)}
                className="fluent-focus h-8 px-3 rounded-[6px] text-xs font-medium border transition-colors whitespace-nowrap shrink-0"
                style={{
                  backgroundColor: active ? 'var(--np-accent-soft)' : 'var(--np-surface-bg)',
                  borderColor: active ? 'var(--np-accent)' : 'var(--np-border)',
                  color: active ? 'var(--np-accent)' : 'var(--np-text-muted)',
                }}
              >
                {item.label}
              </button>
            );
          })}
        </div>

        <div className="flex items-center gap-2 shrink-0">
          <button
            type="button"
            onClick={onMarkAllRead}
            disabled={unreadCount === 0}
            className="fluent-control fluent-focus h-8 px-3 text-xs font-medium inline-flex items-center gap-1.5 disabled:opacity-45 disabled:cursor-not-allowed whitespace-nowrap shrink-0"
          >
            <CheckCheck className="w-3.5 h-3.5" aria-hidden="true" />
            Marcar leídos ({unreadCount})
          </button>
          <button
            type="button"
            onClick={onClearEvents}
            disabled={events.length === 0}
            className="fluent-control fluent-focus h-8 px-3 text-xs font-medium inline-flex items-center gap-1.5 disabled:opacity-45 disabled:cursor-not-allowed whitespace-nowrap shrink-0"
          >
            <Trash2 className="w-3.5 h-3.5" aria-hidden="true" />
            Limpiar
          </button>
        </div>
      </div>

      {filtered.length === 0 ? (
        <div className="fluent-panel px-6 py-14 text-center">
          <p className="text-sm font-medium text-[var(--np-text)]">
            Sin eventos registrados para este filtro
          </p>
          <p className="mt-1 text-xs text-[var(--np-text-muted)]">
            Aquí aparecerán las caídas, picos de latencia y recuperaciones detectadas automáticamente.
          </p>
        </div>
      ) : (
        <div className="fluent-panel overflow-x-auto">
          <table className="w-full text-left border-collapse min-w-[680px]">
            <thead>
              <tr className="border-b border-[var(--np-border)] text-[11px] font-semibold text-[var(--np-text-muted)]">
                <th className="py-2.5 px-4">Severidad</th>
                <th className="py-2.5 px-3">Equipo</th>
                <th className="py-2.5 px-3">Detalle</th>
                <th className="py-2.5 px-3 text-right">Local / WAN</th>
                <th className="py-2.5 px-4 text-right">Fecha</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-[var(--np-border)] text-xs">
              {filtered.map((ev) => (
                <tr
                  key={ev.id}
                  className="hover:bg-[var(--np-surface-hover)] transition-colors"
                  style={{ opacity: ev.read ? 0.85 : 1 }}
                >
                  <td className="py-2.5 px-4 whitespace-nowrap">
                    <SeverityTextIndicator severity={ev.severity} />
                  </td>
                  <td className="py-2.5 px-3 whitespace-nowrap font-medium text-[var(--np-text)]">
                    {ev.deviceId ? (
                      <button
                        type="button"
                        onClick={() => onSelectDevice(ev.deviceId!)}
                        className="hover:underline text-left"
                        style={{ color: 'var(--np-accent)' }}
                      >
                        {ev.deviceName}
                      </button>
                    ) : (
                      ev.deviceName
                    )}
                  </td>
                  <td className="py-2.5 px-3 text-[var(--np-text-muted)]">
                    <span className="font-medium text-[var(--np-text)]">{ev.title}</span>
                    <span className="mx-1.5" aria-hidden="true">
                      ·
                    </span>
                    <span>{ev.detail}</span>
                  </td>
                  <td className="py-2.5 px-3 text-right font-mono tabular-nums whitespace-nowrap text-[var(--np-text-muted)]">
                    {ev.localMs === null && ev.internetMs === null
                      ? '—'
                      : `${formatMs(ev.localMs)} / ${formatMs(ev.internetMs)}`}
                  </td>
                  <td className="py-2.5 px-4 text-right font-mono tabular-nums whitespace-nowrap text-[var(--np-text-subtle)]">
                    {formatDateTime(ev.ts)}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </div>
  );
}
