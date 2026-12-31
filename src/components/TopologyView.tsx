import { useMemo } from 'react';
import { DeviceGroup, NetworkDevice } from '../types/app';
import {
  computeTopologyLayout,
  DEVICE_TYPE_LABELS,
  formatMs,
  STATUS_LABELS,
} from '../services/backend';
import { getStatusColorVar } from './FluentBits';

interface TopologyViewProps {
  devices: NetworkDevice[];
  groups: DeviceGroup[];
  selectedDeviceId: string | null;
  onSelectDevice: (deviceId: string) => void;
}

export function TopologyView({
  devices,
  groups,
  selectedDeviceId,
  onSelectDevice,
}: TopologyViewProps) {
  const layout = useMemo(() => computeTopologyLayout(devices), [devices]);
  const groupNameMap = useMemo(
    () => new Map(groups.map((g) => [g.id, g.name])),
    [groups],
  );

  const nodeW = 190;
  const nodeH = 74;

  if (devices.length === 0) {
    return (
      <div className="fluent-panel px-6 py-16 text-center animate-np-in">
        <p className="text-sm font-medium text-[var(--np-text)]">
          No hay equipos para dibujar la topología
        </p>
        <p className="mt-1 text-xs text-[var(--np-text-muted)]">
          Añade equipos y asigna un nodo padre para visualizar las conexiones de tu red.
        </p>
      </div>
    );
  }

  return (
    <div className="space-y-4 animate-np-in">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 className="text-base font-semibold text-[var(--np-text)]">
            Topología jerárquica de la red
          </h2>
          <p className="text-xs text-[var(--np-text-muted)]">
            Haz clic en cualquier nodo para abrir su historial de latencia, simular fallos o editar su nodo padre.
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-4 text-xs text-[var(--np-text-muted)]">
          <span className="inline-flex items-center gap-1.5">
            <span
              className="w-3 h-0.5"
              style={{ backgroundColor: 'var(--np-ok)' }}
              aria-hidden="true"
            />
            En línea
          </span>
          <span className="inline-flex items-center gap-1.5">
            <span
              className="w-3 h-0.5"
              style={{ backgroundColor: 'var(--np-warn)' }}
              aria-hidden="true"
            />
            Latencia alta
          </span>
          <span className="inline-flex items-center gap-1.5">
            <span
              className="w-3 border-t-2 border-dashed"
              style={{ borderColor: 'var(--np-err)' }}
              aria-hidden="true"
            />
            Sin respuesta
          </span>
        </div>
      </div>

      <div className="fluent-panel p-4 overflow-x-auto">
        <svg
          viewBox={`0 0 ${layout.width} ${layout.height}`}
          className="w-full h-auto min-w-[780px] block"
          role="img"
          aria-label="Mapa interactivo de topología de red"
        >
          {/* Enlaces padre -> hijo */}
          {layout.edges.map((edge) => {
            const color = getStatusColorVar(edge.status);
            const midY = (edge.y1 + edge.y2) / 2;
            const d = `M ${edge.x1} ${edge.y1} C ${edge.x1} ${midY}, ${edge.x2} ${midY}, ${edge.x2} ${edge.y2}`;
            const labelX = (edge.x1 + edge.x2) / 2;
            const labelY = midY - 4;

            return (
              <g key={`${edge.fromId}-${edge.toId}`}>
                <path
                  d={d}
                  fill="none"
                  stroke={color}
                  strokeWidth="1.75"
                  strokeDasharray={edge.status === 'offline' ? '5 4' : undefined}
                  opacity="0.85"
                />
                <rect
                  x={labelX - 30}
                  y={labelY - 11}
                  width="60"
                  height="16"
                  rx="4"
                  fill="var(--np-surface-bg)"
                  stroke="var(--np-border)"
                  strokeWidth="0.75"
                />
                <text
                  x={labelX}
                  y={labelY}
                  textAnchor="middle"
                  fill={edge.status === 'offline' ? 'var(--np-err)' : 'var(--np-text-muted)'}
                  fontSize="9.5"
                  fontFamily="var(--font-mono)"
                >
                  {edge.latencyLabel}
                </text>
              </g>
            );
          })}

          {/* Nodos */}
          {layout.nodes.map(({ device, x, y }) => {
            const isSelected = device.id === selectedDeviceId;
            const color = getStatusColorVar(device.status);
            const groupName = groupNameMap.get(device.groupId) ?? '';
            const shortName =
              device.name.length > 22 ? `${device.name.slice(0, 21)}…` : device.name;

            return (
              <g
                key={device.id}
                transform={`translate(${x}, ${y})`}
                onClick={() => onSelectDevice(device.id)}
                className="cursor-pointer"
                role="button"
                tabIndex={0}
                aria-label={`${device.name}, ${STATUS_LABELS[device.status]}, local ${formatMs(device.metrics.localMs)}`}
                onKeyDown={(e) => {
                  if (e.key === 'Enter' || e.key === ' ') {
                    e.preventDefault();
                    onSelectDevice(device.id);
                  }
                }}
              >
                <rect
                  width={nodeW}
                  height={nodeH}
                  rx="8"
                  fill="var(--np-surface-alt)"
                  stroke={isSelected ? 'var(--np-accent)' : 'var(--np-border-strong)'}
                  strokeWidth={isSelected ? '2' : '1'}
                />
                <rect
                  x="10"
                  y="11"
                  width="6"
                  height="6"
                  rx="2"
                  fill={color}
                />
                <text
                  x="22"
                  y="18"
                  fill="var(--np-text)"
                  fontSize="11.5"
                  fontWeight="600"
                  fontFamily="var(--font-sans)"
                >
                  {shortName}
                </text>
                <text
                  x="12"
                  y="35"
                  fill="var(--np-text-muted)"
                  fontSize="10"
                  fontFamily="var(--font-mono)"
                >
                  {device.host}
                </text>
                <line
                  x1="12"
                  y1="44"
                  x2={nodeW - 12}
                  y2="44"
                  stroke="var(--np-border)"
                  strokeWidth="1"
                />
                <text
                  x="12"
                  y="60"
                  fill="var(--np-text-subtle)"
                  fontSize="9.5"
                  fontFamily="var(--font-sans)"
                >
                  {DEVICE_TYPE_LABELS[device.type]} · {groupName.slice(0, 11)}
                </text>
                <text
                  x={nodeW - 12}
                  y="60"
                  textAnchor="end"
                  fill={color}
                  fontSize="9.5"
                  fontWeight="600"
                  fontFamily="var(--font-mono)"
                >
                  {device.supportsInternetPing
                    ? formatMs(device.metrics.internetMs)
                    : STATUS_LABELS[device.status]}
                </text>
              </g>
            );
          })}
        </svg>
      </div>
    </div>
  );
}
