import { useState } from 'react';
import {
  Pause,
  Pencil,
  Play,
  RefreshCw,
  Terminal,
  Trash2,
  X,
} from 'lucide-react';
import {
  CredentialProfile,
  DeviceGroup,
  FaultMode,
  NetworkDevice,
} from '../types/app';
import {
  DEVICE_TYPE_LABELS,
  FAULT_MODE_LABELS,
  formatMs,
  formatTime,
  getEffectiveCredential,
  PROTOCOL_LABELS,
} from '../services/backend';
import { DeviceTypeIcon, StatusTextIndicator } from './FluentBits';
import { DetailedLatencyChart } from './LatencyCharts';
import { FluentTooltip } from './FluentTooltip';

interface DeviceInspectorProps {
  device: NetworkDevice;
  groups: DeviceGroup[];
  credentialProfiles: CredentialProfile[];
  parentName: string | null;
  onClose: () => void;
  onPingNow: (deviceId: string) => void;
  onTogglePause: (deviceId: string) => void;
  onSetFaultMode: (deviceId: string, mode: FaultMode) => void;
  onOpenTerminal: (deviceId: string) => void;
  onEdit: (device: NetworkDevice) => void;
  onDelete: (deviceId: string) => void;
}

export function DeviceInspector({
  device,
  groups,
  credentialProfiles,
  parentName,
  onClose,
  onPingNow,
  onTogglePause,
  onSetFaultMode,
  onOpenTerminal,
  onEdit,
  onDelete,
}: DeviceInspectorProps) {
  const [confirmDelete, setConfirmDelete] = useState(false);
  const groupName = groups.find((g) => g.id === device.groupId)?.name ?? 'Sin grupo';
  const cred = getEffectiveCredential(device, credentialProfiles);

  return (
    <aside
      aria-label={`Detalle de ${device.name}`}
      className="fluent-overlay fixed inset-y-0 right-0 z-40 w-full max-w-[440px] flex flex-col border-t-0 border-r-0 border-b-0 shadow-2xl animate-np-in"
    >
      {/* Cabecera */}
      <div className="px-5 py-4 border-b border-[var(--np-border)] flex items-start justify-between gap-3">
        <div className="flex items-start gap-3 min-w-0">
          <div
            className="w-9 h-9 rounded-[6px] flex items-center justify-center shrink-0 mt-0.5"
            style={{
              backgroundColor: 'var(--np-surface-alt)',
              color: 'var(--np-accent)',
            }}
          >
            <DeviceTypeIcon type={device.type} className="w-4 h-4" />
          </div>
          <div className="min-w-0">
            <h2 className="text-sm font-semibold text-[var(--np-text)] truncate">
              {device.name}
            </h2>
            <p className="text-xs font-mono tabular-nums text-[var(--np-text-muted)] mt-0.5">
              {device.host}
              {device.port > 0 ? `:${device.port}` : ''} · {PROTOCOL_LABELS[device.protocol]}
            </p>
            <div className="mt-1.5 flex items-center gap-2">
              <StatusTextIndicator status={device.status} compact />
              <span className="text-[11px] text-[var(--np-text-subtle)]">
                Últ. {formatTime(device.metrics.lastCheckedTs)}
              </span>
            </div>
          </div>
        </div>

        <FluentTooltip text="Cerrar panel de detalle" side="left">
          <button
            type="button"
            onClick={onClose}
            aria-label="Cerrar panel de detalle"
            className="fluent-control fluent-focus w-8 h-8 inline-flex items-center justify-center shrink-0"
          >
            <X className="w-4 h-4" />
          </button>
        </FluentTooltip>
      </div>

      {/* Cuerpo scrollable */}
      <div className="flex-1 overflow-y-auto px-5 py-4 space-y-5">
        <section>
          <h3 className="text-xs font-semibold text-[var(--np-text)] mb-2.5">
            Historial de latencia y pérdida
          </h3>
          <DetailedLatencyChart
            history={device.history}
            showInternet={device.supportsInternetPing}
            warnLocalMs={device.warnLocalMs}
            warnInternetMs={device.warnInternetMs}
          />
        </section>

        <section className="pt-4 border-t border-[var(--np-border)]">
          <h3 className="text-xs font-semibold text-[var(--np-text)] mb-2.5">
            Métricas actuales
          </h3>
          <dl className="grid grid-cols-2 gap-x-4 gap-y-3 text-xs">
            <div>
              <dt className="text-[var(--np-text-subtle)]">Local (mín / prom / máx)</dt>
              <dd className="font-mono tabular-nums text-[var(--np-text)] mt-0.5">
                {formatMs(device.metrics.minLocalMs)} / {formatMs(device.metrics.avgLocalMs)} /{' '}
                {formatMs(device.metrics.maxLocalMs)}
              </dd>
            </div>
            <div>
              <dt className="text-[var(--np-text-subtle)]">
                Internet {device.supportsInternetPing ? `(${device.internetTarget})` : ''}
              </dt>
              <dd className="font-mono tabular-nums text-[var(--np-text)] mt-0.5">
                {device.supportsInternetPing
                  ? `${formatMs(device.metrics.minInternetMs)} / ${formatMs(device.metrics.avgInternetMs)} / ${formatMs(device.metrics.maxInternetMs)}`
                  : 'No aplica'}
              </dd>
            </div>
            <div>
              <dt className="text-[var(--np-text-subtle)]">Jitter / Pérdida</dt>
              <dd className="font-mono tabular-nums text-[var(--np-text)] mt-0.5">
                {formatMs(device.metrics.jitterMs)} · {device.metrics.packetLossPct}%
              </dd>
            </div>
            <div>
              <dt className="text-[var(--np-text-subtle)]">CPU / Uptime</dt>
              <dd className="font-mono tabular-nums text-[var(--np-text)] mt-0.5">
                {device.metrics.cpuPct !== null ? `${device.metrics.cpuPct}%` : '—'} ·{' '}
                {device.metrics.uptimeText}
              </dd>
            </div>
          </dl>
        </section>

        <section className="pt-4 border-t border-[var(--np-border)]">
          <h3 className="text-xs font-semibold text-[var(--np-text)] mb-2.5">
            Ficha del equipo
          </h3>
          <dl className="space-y-2 text-xs">
            <div className="flex justify-between gap-4">
              <dt className="text-[var(--np-text-subtle)]">Tipo / Modelo</dt>
              <dd className="text-[var(--np-text)] text-right">
                {DEVICE_TYPE_LABELS[device.type]} · {device.model}
              </dd>
            </div>
            <div className="flex justify-between gap-4">
              <dt className="text-[var(--np-text-subtle)]">Firmware</dt>
              <dd className="text-[var(--np-text)] font-mono text-right">{device.firmware}</dd>
            </div>
            <div className="flex justify-between gap-4">
              <dt className="text-[var(--np-text-subtle)]">Grupo</dt>
              <dd className="text-[var(--np-text)] text-right">{groupName}</dd>
            </div>
            <div className="flex justify-between gap-4">
              <dt className="text-[var(--np-text-subtle)]">Nodo padre (topología)</dt>
              <dd className="text-[var(--np-text)] text-right">{parentName ?? 'Raíz de red'}</dd>
            </div>
            <div className="flex justify-between gap-4">
              <dt className="text-[var(--np-text-subtle)]">Credencial SSH/API</dt>
              <dd className="text-[var(--np-text)] text-right">
                {cred.mode === 'shared' && cred.profileName
                  ? `${cred.profileName} (${cred.username})`
                  : cred.mode === 'custom'
                    ? `${cred.username} (propia)`
                    : 'Sin credencial'}
                {cred.mode !== 'none' && (
                  <span className="block text-[11px] text-[var(--np-text-subtle)]">
                    {cred.hasPasswordInSession
                      ? 'Contraseña activa en sesión'
                      : 'Sin contraseña en sesión'}
                  </span>
                )}
              </dd>
            </div>
            <div className="flex justify-between gap-4">
              <dt className="text-[var(--np-text-subtle)]">Umbrales alerta</dt>
              <dd className="text-[var(--np-text)] font-mono tabular-nums text-right">
                Local {device.warnLocalMs} ms · WAN {device.warnInternetMs} ms
              </dd>
            </div>
          </dl>
          {device.notes && (
            <p className="mt-3 text-xs text-[var(--np-text-muted)] leading-relaxed">
              {device.notes}
            </p>
          )}
        </section>

        <section className="pt-4 border-t border-[var(--np-border)]">
          <label
            htmlFor="fault-mode-select"
            className="block text-xs font-semibold text-[var(--np-text)] mb-1.5"
          >
            Prueba de alertas (modo simulación)
          </label>
          <select
            id="fault-mode-select"
            value={device.faultMode}
            onChange={(e) => onSetFaultMode(device.id, e.target.value as FaultMode)}
            className="fluent-control fluent-focus w-full h-9 px-3 text-xs"
          >
            {(Object.keys(FAULT_MODE_LABELS) as FaultMode[]).map((mode) => (
              <option key={mode} value={mode}>
                {FAULT_MODE_LABELS[mode]}
              </option>
            ))}
          </select>
        </section>
      </div>

      {/* Acciones al pie */}
      <div className="px-5 py-3.5 border-t border-[var(--np-border)] space-y-2.5">
        <div className="grid grid-cols-3 gap-2">
          <FluentTooltip text="Ejecutar un sondeo local e internet inmediato" side="top">
            <button
              type="button"
              onClick={() => onPingNow(device.id)}
              className="fluent-control fluent-focus w-full h-8 px-2 text-xs font-medium inline-flex items-center justify-center gap-1.5"
            >
              <RefreshCw className="w-3.5 h-3.5" aria-hidden="true" />
              Probar
            </button>
          </FluentTooltip>

          <FluentTooltip
            text={
              device.paused
                ? 'Volver a incluir este equipo en el ciclo automático'
                : 'Detener temporalmente el sondeo de este equipo'
            }
            side="top"
          >
            <button
              type="button"
              onClick={() => onTogglePause(device.id)}
              className="fluent-control fluent-focus w-full h-8 px-2 text-xs font-medium inline-flex items-center justify-center gap-1.5"
            >
              {device.paused ? (
                <>
                  <Play className="w-3.5 h-3.5" aria-hidden="true" />
                  Reanudar
                </>
              ) : (
                <>
                  <Pause className="w-3.5 h-3.5" aria-hidden="true" />
                  Pausar
                </>
              )}
            </button>
          </FluentTooltip>

          <FluentTooltip text="Abrir consola SSH simulada para este equipo" side="top">
            <button
              type="button"
              onClick={() => onOpenTerminal(device.id)}
              className="fluent-focus w-full h-8 px-2 rounded-[6px] text-xs font-medium inline-flex items-center justify-center gap-1.5"
              style={{
                backgroundColor: 'var(--np-accent)',
                color: 'var(--np-accent-contrast)',
              }}
            >
              <Terminal className="w-3.5 h-3.5" aria-hidden="true" />
              SSH
            </button>
          </FluentTooltip>
        </div>

        <div className="flex items-center justify-between gap-2">
          <button
            type="button"
            onClick={() => onEdit(device)}
            className="fluent-control fluent-focus h-8 px-3 text-xs font-medium inline-flex items-center gap-1.5"
          >
            <Pencil className="w-3.5 h-3.5" aria-hidden="true" />
            Editar equipo
          </button>

          {confirmDelete ? (
            <div className="flex items-center gap-1.5">
              <button
                type="button"
                onClick={() => setConfirmDelete(false)}
                className="fluent-control fluent-focus h-8 px-2.5 text-xs"
              >
                Cancelar
              </button>
              <button
                type="button"
                onClick={() => {
                  setConfirmDelete(false);
                  onDelete(device.id);
                }}
                className="fluent-focus h-8 px-3 rounded-[6px] text-xs font-medium"
                style={{ backgroundColor: 'var(--np-err)', color: '#ffffff' }}
              >
                Confirmar baja
              </button>
            </div>
          ) : (
            <button
              type="button"
              onClick={() => setConfirmDelete(true)}
              className="fluent-control fluent-focus h-8 px-3 text-xs font-medium inline-flex items-center gap-1.5"
              style={{ color: 'var(--np-err)' }}
            >
              <Trash2 className="w-3.5 h-3.5" aria-hidden="true" />
              Eliminar
            </button>
          )}
        </div>
      </div>
    </aside>
  );
}
