import { useEffect, useRef, useState } from 'react';
import {
  Bell,
  LayoutGrid,
  Pause,
  Play,
  RefreshCw,
} from 'lucide-react';
import { DashboardSummary } from '../types/app';
import { APP_BRAND_NAME, formatMs } from '../services/backend';
import { FluentTooltip } from './FluentTooltip';
import { AppBrandIcon } from './AppIconPreview';

interface SystemTrayPreviewProps {
  summary: DashboardSummary;
  monitoringActive: boolean;
  onOpenDashboard: () => void;
  onOpenEvents: () => void;
  onPollNow: () => void;
  onToggleMonitoring: () => void;
  onTestAlert: () => void;
}

/** Simulador interactivo del icono de bandeja de notificaciones de Windows 11. */
export function SystemTrayPreview({
  summary,
  monitoringActive,
  onOpenDashboard,
  onOpenEvents,
  onPollNow,
  onToggleMonitoring,
  onTestAlert,
}: SystemTrayPreviewProps) {
  const [open, setOpen] = useState(false);
  const containerRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!open) return;
    const onDocClick = (e: MouseEvent) => {
      if (!containerRef.current?.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setOpen(false);
    };
    document.addEventListener('mousedown', onDocClick);
    document.addEventListener('keydown', onKeyDown);
    return () => {
      document.removeEventListener('mousedown', onDocClick);
      document.removeEventListener('keydown', onKeyDown);
    };
  }, [open]);

  const badgeCount = summary.offline > 0 ? summary.offline : summary.unreadEvents;
  const trayColor =
    summary.offline > 0
      ? 'var(--np-err)'
      : summary.degraded > 0
        ? 'var(--np-warn)'
        : 'var(--np-ok)';

  const tooltipSummary = `Bandeja de Windows (vista previa): ${summary.online} en línea · ${summary.degraded} latencia alta · ${summary.offline} caídos · WAN ${formatMs(summary.avgInternetMs)}`;

  return (
    <div ref={containerRef} className="relative shrink-0">
      <FluentTooltip text={tooltipSummary} side="bottom" disabled={open}>
        <button
          type="button"
          onClick={() => setOpen((v) => !v)}
          aria-expanded={open}
          aria-haspopup="menu"
          aria-label="Vista previa del icono de bandeja de Windows"
          className="fluent-control fluent-focus h-8 px-2.5 text-xs inline-flex items-center gap-1.5 relative"
        >
          <span
            className="w-5 h-5 rounded-[5px] inline-flex items-center justify-center shrink-0 ring-1"
            style={{ ['--tw-ring-color' as string]: trayColor }}
          >
            <AppBrandIcon size={18} />
          </span>
          <span className="hidden md:inline text-[var(--np-text-muted)] whitespace-nowrap">
            Bandeja
          </span>
          {badgeCount > 0 && (
            <span
              className="text-[10px] font-mono tabular-nums font-semibold"
              style={{ color: summary.offline > 0 ? 'var(--np-err)' : 'var(--np-warn)' }}
            >
              {badgeCount}
            </span>
          )}
        </button>
      </FluentTooltip>

      {open && (
        <div
          role="menu"
          aria-label="Menú rápido de la bandeja del sistema"
          className="fluent-overlay absolute right-0 top-full mt-2 z-50 w-72 rounded-[8px] shadow-2xl overflow-hidden animate-np-in"
        >
          <div className="px-3.5 py-3 border-b border-[var(--np-border)]">
            <div className="flex items-center justify-between gap-2">
              <span className="text-xs font-semibold text-[var(--np-text)] inline-flex items-center gap-1.5">
                <AppBrandIcon size={16} />
                {APP_BRAND_NAME} · Bandeja Win11
              </span>
              <span
                className="text-[11px] font-medium"
                style={{ color: trayColor }}
              >
                {summary.offline > 0
                  ? `${summary.offline} sin respuesta`
                  : summary.degraded > 0
                    ? `${summary.degraded} con alerta`
                    : 'Nominal'}
              </span>
            </div>
            <p className="mt-1 text-[11px] font-mono tabular-nums text-[var(--np-text-muted)]">
              Local {formatMs(summary.avgLocalMs)} · WAN {formatMs(summary.avgInternetMs)} ·{' '}
              {summary.online}/{summary.total} activos
            </p>
          </div>

          <div className="p-1.5 space-y-0.5 text-xs">
            <button
              type="button"
              role="menuitem"
              onClick={() => {
                onOpenDashboard();
                setOpen(false);
              }}
              className="w-full h-8 px-2.5 rounded-[5px] flex items-center gap-2.5 text-left text-[var(--np-text)] hover:bg-[var(--np-surface-hover)] transition-colors"
            >
              <LayoutGrid className="w-3.5 h-3.5 text-[var(--np-text-muted)]" aria-hidden="true" />
              Abrir panel de equipos
            </button>

            <button
              type="button"
              role="menuitem"
              onClick={() => {
                onPollNow();
                setOpen(false);
              }}
              className="w-full h-8 px-2.5 rounded-[5px] flex items-center gap-2.5 text-left text-[var(--np-text)] hover:bg-[var(--np-surface-hover)] transition-colors"
            >
              <RefreshCw className="w-3.5 h-3.5 text-[var(--np-text-muted)]" aria-hidden="true" />
              Probar todos ahora
            </button>

            <button
              type="button"
              role="menuitem"
              onClick={() => {
                onToggleMonitoring();
                setOpen(false);
              }}
              className="w-full h-8 px-2.5 rounded-[5px] flex items-center gap-2.5 text-left text-[var(--np-text)] hover:bg-[var(--np-surface-hover)] transition-colors"
            >
              {monitoringActive ? (
                <Pause className="w-3.5 h-3.5 text-[var(--np-text-muted)]" aria-hidden="true" />
              ) : (
                <Play className="w-3.5 h-3.5 text-[var(--np-text-muted)]" aria-hidden="true" />
              )}
              {monitoringActive ? 'Pausar monitoreo' : 'Reanudar monitoreo'}
            </button>

            <button
              type="button"
              role="menuitem"
              onClick={() => {
                onOpenEvents();
                setOpen(false);
              }}
              className="w-full h-8 px-2.5 rounded-[5px] flex items-center justify-between text-left text-[var(--np-text)] hover:bg-[var(--np-surface-hover)] transition-colors"
            >
              <span className="inline-flex items-center gap-2.5">
                <Bell className="w-3.5 h-3.5 text-[var(--np-text-muted)]" aria-hidden="true" />
                Ver eventos y alertas
              </span>
              {summary.unreadEvents > 0 && (
                <span
                  className="text-[11px] font-mono tabular-nums font-semibold"
                  style={{ color: 'var(--np-err)' }}
                >
                  {summary.unreadEvents}
                </span>
              )}
            </button>

            <div className="my-1 border-t border-[var(--np-border)]" />

            <button
              type="button"
              role="menuitem"
              onClick={() => {
                onTestAlert();
                setOpen(false);
              }}
              className="w-full h-8 px-2.5 rounded-[5px] flex items-center gap-2.5 text-left font-medium hover:bg-[var(--np-surface-hover)] transition-colors"
              style={{ color: 'var(--np-accent)' }}
            >
              <Bell className="w-3.5 h-3.5" aria-hidden="true" />
              Probar notificación de alerta
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
