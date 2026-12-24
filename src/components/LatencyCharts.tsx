import { LatencySample } from '../types/app';
import { formatMs, formatTime } from '../services/backend';

function buildLinePath(
  samples: LatencySample[],
  accessor: (s: LatencySample) => number | null,
  width: number,
  height: number,
  padX: number,
  padY: number,
  maxValue: number,
): string {
  if (samples.length === 0) return '';
  const innerW = width - padX * 2;
  const innerH = height - padY * 2;
  const stepX = samples.length > 1 ? innerW / (samples.length - 1) : 0;

  let path = '';
  let drawing = false;

  samples.forEach((sample, idx) => {
    const val = accessor(sample);
    if (val === null || Number.isNaN(val)) {
      drawing = false;
      return;
    }
    const x = padX + idx * stepX;
    const ratio = Math.min(val / maxValue, 1);
    const y = padY + (1 - ratio) * innerH;
    path += `${drawing ? 'L' : 'M'}${x.toFixed(1)},${y.toFixed(1)} `;
    drawing = true;
  });

  return path.trim();
}

/** Mini sparkline SVG de doble serie (local e internet) para tarjetas de equipo. */
export function LatencySparkline({
  history,
  showInternet,
  warnLocalMs,
  warnInternetMs,
  height = 46,
}: {
  history: LatencySample[];
  showInternet: boolean;
  warnLocalMs: number;
  warnInternetMs: number;
  height?: number;
}) {
  const width = 260;
  const padX = 2;
  const padY = height <= 34 ? 3 : 5;

  const localVals = history.map((s) => s.localMs).filter((v): v is number => v !== null);
  const wanVals = showInternet
    ? history.map((s) => s.internetMs).filter((v): v is number => v !== null)
    : [];
  const allVals = [...localVals, ...wanVals];

  const dynamicMax = allVals.length > 0 ? Math.max(...allVals) : 20;
  const baselineMax = showInternet ? Math.max(warnInternetMs * 0.85, 60) : Math.max(warnLocalMs, 20);
  const maxVal = Math.max(dynamicMax * 1.15, baselineMax);

  const localPath = buildLinePath(history, (s) => s.localMs, width, height, padX, padY, maxVal);
  const wanPath = showInternet
    ? buildLinePath(history, (s) => s.internetMs, width, height, padX, padY, maxVal)
    : '';

  // Marcas discretas de pérdida de paquetes en la base
  const innerW = width - padX * 2;
  const stepX = history.length > 1 ? innerW / (history.length - 1) : 0;

  return (
    <div className="w-full relative" style={{ height: `${height}px` }}>
      <svg
        viewBox={`0 0 ${width} ${height}`}
        preserveAspectRatio="none"
        className="w-full h-full overflow-visible"
        role="img"
        aria-label="Historial compacto de latencia local e internet"
      >
        <line
          x1={padX}
          y1={height - padY}
          x2={width - padX}
          y2={height - padY}
          stroke="var(--np-border)"
          strokeWidth="1"
        />
        <line
          x1={padX}
          y1={height / 2}
          x2={width - padX}
          y2={height / 2}
          stroke="var(--np-border)"
          strokeWidth="0.75"
          strokeDasharray="2 3"
          opacity="0.7"
        />

        {wanPath && (
          <path
            d={wanPath}
            fill="none"
            stroke="var(--np-text-subtle)"
            strokeWidth="1.6"
            strokeLinecap="round"
            strokeLinejoin="round"
            strokeDasharray="3 2"
          />
        )}

        {localPath && (
          <path
            d={localPath}
            fill="none"
            stroke="var(--np-accent)"
            strokeWidth="2"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
        )}

        {history.map((s, idx) => {
          if (s.packetLossPct < 15) return null;
          const x = padX + idx * stepX;
          return (
            <rect
              key={s.ts}
              x={x - 1.5}
              y={height - 4}
              width="3"
              height="4"
              rx="1"
              fill="var(--np-err)"
              opacity="0.85"
            />
          );
        })}
      </svg>
    </div>
  );
}

/** Gráfico histórico detallado para el panel de inspección del equipo. */
export function DetailedLatencyChart({
  history,
  showInternet,
  warnLocalMs,
  warnInternetMs,
}: {
  history: LatencySample[];
  showInternet: boolean;
  warnLocalMs: number;
  warnInternetMs: number;
}) {
  const width = 420;
  const height = 168;
  const padLeft = 40;
  const padRight = 10;
  const padTop = 14;
  const padBottom = 26;
  const innerW = width - padLeft - padRight;
  const innerH = height - padTop - padBottom;

  const localVals = history.map((s) => s.localMs).filter((v): v is number => v !== null);
  const wanVals = showInternet
    ? history.map((s) => s.internetMs).filter((v): v is number => v !== null)
    : [];
  const allVals = [...localVals, ...wanVals];

  const rawMax = allVals.length ? Math.max(...allVals) : 40;
  const thresholdMax = showInternet ? warnInternetMs : warnLocalMs;
  const maxVal = Math.max(Math.ceil((Math.max(rawMax, thresholdMax * 0.6) * 1.2) / 10) * 10, 20);

  const stepX = history.length > 1 ? innerW / (history.length - 1) : 0;

  const makePath = (accessor: (s: LatencySample) => number | null) => {
    let d = '';
    let active = false;
    history.forEach((s, i) => {
      const v = accessor(s);
      if (v === null) {
        active = false;
        return;
      }
      const x = padLeft + i * stepX;
      const y = padTop + (1 - Math.min(v / maxVal, 1)) * innerH;
      d += `${active ? 'L' : 'M'}${x.toFixed(1)},${y.toFixed(1)} `;
      active = true;
    });
    return d.trim();
  };

  const localPath = makePath((s) => s.localMs);
  const wanPath = showInternet ? makePath((s) => s.internetMs) : '';

  const yTicks = [0, 0.5, 1].map((ratio) => ({
    y: padTop + (1 - ratio) * innerH,
    label: `${Math.round(ratio * maxVal)}`,
  }));

  const firstTs = history[0]?.ts;
  const midTs = history[Math.floor(history.length / 2)]?.ts;
  const lastTs = history[history.length - 1]?.ts;

  const latest = history[history.length - 1];

  return (
    <div className="space-y-2">
      <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
        <div className="flex items-center gap-4">
          <span className="inline-flex items-center gap-1.5 text-[var(--np-text)]">
            <span
              className="w-3 h-0.5 rounded-full"
              style={{ backgroundColor: 'var(--np-accent)' }}
              aria-hidden="true"
            />
            Local ({formatMs(latest?.localMs ?? null)})
          </span>
          {showInternet && (
            <span className="inline-flex items-center gap-1.5 text-[var(--np-text-muted)]">
              <span
                className="w-3 border-t-2 border-dashed"
                style={{ borderColor: 'var(--np-text-subtle)' }}
                aria-hidden="true"
              />
              Internet ({formatMs(latest?.internetMs ?? null)})
            </span>
          )}
        </div>
        <span className="text-[var(--np-text-subtle)] font-mono tabular-nums">
          {history.length} muestras
        </span>
      </div>

      <svg
        viewBox={`0 0 ${width} ${height}`}
        className="w-full h-[168px] block"
        role="img"
        aria-label="Gráfico detallado de latencia en el tiempo"
      >
        {yTicks.map((tick) => (
          <g key={tick.label}>
            <line
              x1={padLeft}
              y1={tick.y}
              x2={width - padRight}
              y2={tick.y}
              stroke="var(--np-border)"
              strokeWidth="1"
              strokeDasharray={tick.label === '0' ? undefined : '2 3'}
            />
            <text
              x={padLeft - 6}
              y={tick.y + 3.5}
              textAnchor="end"
              fill="var(--np-text-subtle)"
              fontSize="10"
              fontFamily="var(--font-mono)"
            >
              {tick.label}
            </text>
          </g>
        ))}

        {/* Pérdida de paquetes como barras sutiles en la base */}
        {history.map((s, idx) => {
          if (s.packetLossPct <= 0) return null;
          const x = padLeft + idx * stepX;
          const barH = Math.max(4, (s.packetLossPct / 100) * 32);
          return (
            <rect
              key={s.ts}
              x={x - 2}
              y={padTop + innerH - barH}
              width="4"
              height={barH}
              rx="1"
              fill="var(--np-err)"
              opacity="0.45"
            />
          );
        })}

        {wanPath && (
          <path
            d={wanPath}
            fill="none"
            stroke="var(--np-text-subtle)"
            strokeWidth="1.75"
            strokeLinecap="round"
            strokeLinejoin="round"
            strokeDasharray="4 3"
          />
        )}

        {localPath && (
          <path
            d={localPath}
            fill="none"
            stroke="var(--np-accent)"
            strokeWidth="2.2"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
        )}

        {/* Etiquetas temporales */}
        {firstTs && (
          <text
            x={padLeft}
            y={height - 6}
            textAnchor="start"
            fill="var(--np-text-subtle)"
            fontSize="9.5"
            fontFamily="var(--font-mono)"
          >
            {formatTime(firstTs)}
          </text>
        )}
        {midTs && (
          <text
            x={padLeft + innerW / 2}
            y={height - 6}
            textAnchor="middle"
            fill="var(--np-text-subtle)"
            fontSize="9.5"
            fontFamily="var(--font-mono)"
          >
            {formatTime(midTs)}
          </text>
        )}
        {lastTs && (
          <text
            x={width - padRight}
            y={height - 6}
            textAnchor="end"
            fill="var(--np-text-subtle)"
            fontSize="9.5"
            fontFamily="var(--font-mono)"
          >
            {formatTime(lastTs)}
          </text>
        )}
      </svg>
    </div>
  );
}
