import { RefObject, useEffect, useRef, useState } from 'react';
import {
  FolderPlus,
  LayoutGrid,
  List,
  Pause,
  Play,
  Plus,
  RefreshCw,
  Search,
  SlidersHorizontal,
  Terminal,
  X,
} from 'lucide-react';
import {
  CardColumnsOption,
  CardSizeOption,
  CredentialProfile,
  DashboardSummary,
  DashboardViewMode,
  DeviceFilter,
  DeviceGroup,
  DeviceType,
  NetworkDevice,
} from '../types/app';
import {
  CARD_COLUMNS_OPTIONS,
  CARD_SIZE_LABELS,
  DEVICE_TYPE_LABELS,
  formatMs,
  getCardGridClass,
  getDiagnosisLabel,
  PROTOCOL_LABELS,
} from '../services/backend';
import { DeviceTypeIcon, getStatusColorVar, StatusTextIndicator } from './FluentBits';
import { LatencySparkline } from './LatencyCharts';
import { FluentTooltip } from './FluentTooltip';

interface DashboardViewProps {
  devices: NetworkDevice[];
  allGroups: DeviceGroup[];
  credentialProfiles: CredentialProfile[];
  summary: DashboardSummary;
  filter: DeviceFilter;
  viewMode: DashboardViewMode;
  cardColumns: CardColumnsOption;
  cardSize: CardSizeOption;
  selectedDeviceId: string | null;
  searchInputRef?: RefObject<HTMLInputElement | null>;
  onFilterChange: (patch: Partial<DeviceFilter>) => void;
  onViewModeChange: (mode: DashboardViewMode) => void;
  onCardColumnsChange: (columns: CardColumnsOption) => void;
  onCardSizeChange: (size: CardSizeOption) => void;
  onResetFilters: () => void;
  onSelectDevice: (deviceId: string) => void;
  onOpenTerminalForDevice: (deviceId: string) => void;
  onAddDevice: () => void;
  onManageGroups: () => void;
  onPollNow: (deviceId?: string) => void;
  onPollGroup: (groupId: string) => void;
  onSetGroupPaused: (groupId: string, paused: boolean) => void;
  onAssignProfileToGroup: (groupId: string, profileId: string) => void;
}

export function DashboardView({
  devices,
  allGroups,
  credentialProfiles,
  summary,
  filter,
  viewMode,
  cardColumns,
  cardSize,
  selectedDeviceId,
  searchInputRef,
  onFilterChange,
  onViewModeChange,
  onCardColumnsChange,
  onCardSizeChange,
  onResetFilters,
  onSelectDevice,
  onOpenTerminalForDevice,
  onAddDevice,
  onManageGroups,
  onPollNow,
  onPollGroup,
  onSetGroupPaused,
  onAssignProfileToGroup,
}: DashboardViewProps) {
  const [batchProfileId, setBatchProfileId] = useState(credentialProfiles[0]?.id ?? '');
  const [layoutMenuOpen, setLayoutMenuOpen] = useState(false);
  const layoutMenuRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!layoutMenuOpen) return;
    const onDocClick = (e: MouseEvent) => {
      if (!layoutMenuRef.current?.contains(e.target as Node)) {
        setLayoutMenuOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setLayoutMenuOpen(false);
    };
    document.addEventListener('mousedown', onDocClick);
    document.addEventListener('keydown', onKeyDown);
    return () => {
      document.removeEventListener('mousedown', onDocClick);
      document.removeEventListener('keydown', onKeyDown);
    };
  }, [layoutMenuOpen]);
  const groupNameMap = new Map(allGroups.map((g) => [g.id, g.name]));
  const hasFilters =
    filter.search.trim() !== '' ||
    filter.groupId !== 'all' ||
    filter.status !== 'all' ||
    filter.type !== 'all';

  const activeGroup =
    filter.groupId !== 'all' ? allGroups.find((g) => g.id === filter.groupId) ?? null : null;
  const activeGroupDevices = activeGroup
    ? devices.filter((d) => d.groupId === activeGroup.id)
    : [];
  const allGroupPaused =
    activeGroupDevices.length > 0 && activeGroupDevices.every((d) => d.paused);

  return (
    <div className="space-y-4 animate-np-in">
      {/* Resumen compacto de 4 columnas */}
      <section
        aria-label="Resumen de estado de la red"
        className="grid grid-cols-2 lg:grid-cols-4 gap-3"
      >
        <div className="fluent-panel px-4 py-3.5 min-w-0">
          <p className="text-xs text-[var(--np-text-muted)] leading-snug">En línea</p>
          <div className="mt-1 flex flex-wrap items-baseline justify-between gap-x-2 gap-y-0.5">
            <span
              className="text-2xl font-semibold font-mono tabular-nums"
              style={{ color: 'var(--np-ok)' }}
            >
              {summary.online}
            </span>
            <span className="text-xs text-[var(--np-text-subtle)] tabular-nums">
              de {summary.total} equipos
            </span>
          </div>
        </div>

        <div className="fluent-panel px-4 py-3.5 min-w-0">
          <p className="text-xs text-[var(--np-text-muted)] leading-snug">Con alerta / caídos</p>
          <div className="mt-1 flex flex-wrap items-baseline justify-between gap-x-2 gap-y-0.5">
            <span
              className="text-2xl font-semibold font-mono tabular-nums"
              style={{
                color:
                  summary.offline > 0
                    ? 'var(--np-err)'
                    : summary.degraded > 0
                      ? 'var(--np-warn)'
                      : 'var(--np-text)',
              }}
            >
              {summary.degraded + summary.offline}
            </span>
            <span className="text-xs text-[var(--np-text-subtle)] tabular-nums">
              {summary.degraded} lat. alta · {summary.offline} caídos
            </span>
          </div>
        </div>

        <div className="fluent-panel px-4 py-3.5 min-w-0">
          <p className="text-xs text-[var(--np-text-muted)] leading-snug">Latencia local media</p>
          <div className="mt-1 flex flex-wrap items-baseline justify-between gap-x-2 gap-y-0.5">
            <span className="text-2xl font-semibold font-mono tabular-nums text-[var(--np-text)]">
              {formatMs(summary.avgLocalMs)}
            </span>
            <span className="text-xs text-[var(--np-text-subtle)]">PC ↔ equipo</span>
          </div>
        </div>

        <div className="fluent-panel px-4 py-3.5 min-w-0">
          <p className="text-xs text-[var(--np-text-muted)] leading-snug">Latencia internet media</p>
          <div className="mt-1 flex flex-wrap items-baseline justify-between gap-x-2 gap-y-0.5">
            <span className="text-2xl font-semibold font-mono tabular-nums text-[var(--np-text)]">
              {formatMs(summary.avgInternetMs)}
            </span>
            <span className="text-xs text-[var(--np-text-subtle)]">equipo ↔ WAN</span>
          </div>
        </div>
      </section>

      {/* Barra de filtros compacta */}
      <section
        aria-label="Filtros de equipos"
        className="flex flex-col xl:flex-row xl:items-center gap-2.5 justify-between"
      >
        <div className="flex flex-wrap items-center gap-2">
          <div className="relative min-w-[220px] flex-1 sm:flex-initial">
            <Search
              className="w-3.5 h-3.5 absolute left-3 top-1/2 -translate-y-1/2 text-[var(--np-text-subtle)] pointer-events-none"
              aria-hidden="true"
            />
            <input
              ref={searchInputRef}
              type="text"
              value={filter.search}
              onChange={(e) => onFilterChange({ search: e.target.value })}
              placeholder="Buscar equipo o IP (Ctrl+K)..."
              aria-label="Buscar equipos"
              className="fluent-control fluent-focus w-full sm:w-64 h-9 pl-8 pr-8 text-xs placeholder:text-[var(--np-text-subtle)]"
            />
            {filter.search && (
              <button
                type="button"
                onClick={() => onFilterChange({ search: '' })}
                aria-label="Limpiar búsqueda"
                className="absolute right-2 top-1/2 -translate-y-1/2 text-[var(--np-text-subtle)] hover:text-[var(--np-text)] p-0.5 rounded"
              >
                <X className="w-3.5 h-3.5" />
              </button>
            )}
          </div>

          <select
            value={filter.groupId}
            onChange={(e) => onFilterChange({ groupId: e.target.value })}
            aria-label="Filtrar por grupo"
            className="fluent-control fluent-focus h-9 px-2.5 text-xs"
          >
            <option value="all">Todos los grupos</option>
            {allGroups.map((g) => (
              <option key={g.id} value={g.id}>
                {g.name}
              </option>
            ))}
          </select>

          <select
            value={filter.status}
            onChange={(e) => onFilterChange({ status: e.target.value })}
            aria-label="Filtrar por estado"
            className="fluent-control fluent-focus h-9 px-2.5 text-xs"
          >
            <option value="all">Todos los estados</option>
            <option value="online">En línea</option>
            <option value="degraded">Latencia alta</option>
            <option value="offline">Sin respuesta</option>
            <option value="paused">En pausa</option>
          </select>

          <select
            value={filter.type}
            onChange={(e) => onFilterChange({ type: e.target.value })}
            aria-label="Filtrar por tipo de equipo"
            className="fluent-control fluent-focus h-9 px-2.5 text-xs"
          >
            <option value="all">Todos los tipos</option>
            {(Object.keys(DEVICE_TYPE_LABELS) as DeviceType[]).map((type) => (
              <option key={type} value={type}>
                {DEVICE_TYPE_LABELS[type]}
              </option>
            ))}
          </select>

          {hasFilters && (
            <button
              type="button"
              onClick={onResetFilters}
              className="h-9 px-2.5 text-xs text-[var(--np-accent)] hover:underline whitespace-nowrap shrink-0"
            >
              Limpiar filtros
            </button>
          )}
        </div>

        <div className="flex flex-wrap items-center gap-2 shrink-0">
          {/* Selector Tarjetas / Lista */}
          <div
            role="group"
            aria-label="Modo de visualización"
            className="inline-flex items-center p-0.5 rounded-[6px] border"
            style={{
              backgroundColor: 'var(--np-surface-bg)',
              borderColor: 'var(--np-border)',
            }}
          >
            <FluentTooltip text="Ver equipos en tarjetas con sparklines" side="top">
              <button
                type="button"
                onClick={() => onViewModeChange('cards')}
                aria-label="Vista de tarjetas"
                aria-pressed={viewMode === 'cards'}
                className="fluent-focus h-8 px-2.5 rounded-[5px] text-xs font-medium inline-flex items-center gap-1.5 transition-colors"
                style={{
                  backgroundColor: viewMode === 'cards' ? 'var(--np-accent-soft)' : 'transparent',
                  color: viewMode === 'cards' ? 'var(--np-accent)' : 'var(--np-text-muted)',
                }}
              >
                <LayoutGrid className="w-3.5 h-3.5" aria-hidden="true" />
                <span className="hidden sm:inline">Tarjetas</span>
              </button>
            </FluentTooltip>
            <FluentTooltip text="Ver equipos en lista compacta (ideal para redes grandes)" side="top">
              <button
                type="button"
                onClick={() => {
                  onViewModeChange('table');
                  setLayoutMenuOpen(false);
                }}
                aria-label="Vista de lista compacta"
                aria-pressed={viewMode === 'table'}
                className="fluent-focus h-8 px-2.5 rounded-[5px] text-xs font-medium inline-flex items-center gap-1.5 transition-colors"
                style={{
                  backgroundColor: viewMode === 'table' ? 'var(--np-accent-soft)' : 'transparent',
                  color: viewMode === 'table' ? 'var(--np-accent)' : 'var(--np-text-muted)',
                }}
              >
                <List className="w-3.5 h-3.5" aria-hidden="true" />
                <span className="hidden sm:inline">Lista</span>
              </button>
            </FluentTooltip>
          </div>

          {/* Menú compacto Diseño de tarjetas (solo visible en vista Tarjetas) */}
          {viewMode === 'cards' && (
            <div ref={layoutMenuRef} className="relative">
              <FluentTooltip
                text="Elegir columnas (Auto, 2–5) y tamaño de tarjetas"
                side="top"
                disabled={layoutMenuOpen}
              >
                <button
                  type="button"
                  onClick={() => setLayoutMenuOpen((v) => !v)}
                  aria-expanded={layoutMenuOpen}
                  aria-haspopup="menu"
                  aria-label="Diseño de tarjetas"
                  className="fluent-control fluent-focus h-9 px-3 text-xs font-medium inline-flex items-center gap-1.5 whitespace-nowrap shrink-0"
                  style={
                    layoutMenuOpen
                      ? {
                          borderColor: 'var(--np-accent)',
                          color: 'var(--np-accent)',
                        }
                      : undefined
                  }
                >
                  <SlidersHorizontal className="w-3.5 h-3.5" aria-hidden="true" />
                  <span>Diseño</span>
                  <span className="font-mono tabular-nums text-[11px] text-[var(--np-text-subtle)]">
                    {cardColumns === 'auto' ? 'Auto' : `${cardColumns}c`}
                  </span>
                </button>
              </FluentTooltip>

              {layoutMenuOpen && (
                <div
                  role="menu"
                  aria-label="Configuración de diseño de tarjetas"
                  className="fluent-overlay absolute right-0 top-full mt-2 z-40 w-[268px] rounded-[8px] shadow-2xl p-3.5 space-y-3.5 animate-np-in"
                >
                  <div className="space-y-1.5">
                    <p className="text-[11px] font-semibold text-[var(--np-text)]">
                      Columnas en escritorio
                    </p>
                    <div className="grid grid-cols-5 gap-1">
                      {CARD_COLUMNS_OPTIONS.map((col) => {
                        const active = cardColumns === col;
                        return (
                          <button
                            key={String(col)}
                            type="button"
                            onClick={() => onCardColumnsChange(col)}
                            className="fluent-focus h-8 px-1 rounded-[5px] border text-[11px] font-medium font-mono tabular-nums transition-colors"
                            style={{
                              backgroundColor: active ? 'var(--np-accent-soft)' : 'transparent',
                              borderColor: active ? 'var(--np-accent)' : 'var(--np-border)',
                              color: active ? 'var(--np-accent)' : 'var(--np-text-muted)',
                            }}
                          >
                            {col === 'auto' ? 'Auto' : col}
                          </button>
                        );
                      })}
                    </div>
                  </div>

                  <div className="space-y-1.5 pt-2.5 border-t border-[var(--np-border)]">
                    <p className="text-[11px] font-semibold text-[var(--np-text)]">
                      Tamaño de tarjeta
                    </p>
                    <div className="grid grid-cols-3 gap-1">
                      {(['compact', 'standard', 'large'] as CardSizeOption[]).map((sz) => {
                        const active = cardSize === sz;
                        return (
                          <button
                            key={sz}
                            type="button"
                            onClick={() => onCardSizeChange(sz)}
                            className="fluent-focus h-8 px-1.5 rounded-[5px] border text-[11px] font-medium whitespace-nowrap transition-colors"
                            style={{
                              backgroundColor: active ? 'var(--np-accent-soft)' : 'transparent',
                              borderColor: active ? 'var(--np-accent)' : 'var(--np-border)',
                              color: active ? 'var(--np-accent)' : 'var(--np-text-muted)',
                            }}
                          >
                            {CARD_SIZE_LABELS[sz]}
                          </button>
                        );
                      })}
                    </div>
                  </div>

                  <p className="text-[10px] text-[var(--np-text-subtle)] leading-snug">
                    En pantallas estrechas se adapta automáticamente para mantener las latencias legibles.
                  </p>
                </div>
              )}
            </div>
          )}

          <FluentTooltip text="Crear, renombrar o eliminar grupos de equipos" side="top">
            <button
              type="button"
              onClick={onManageGroups}
              className="fluent-control fluent-focus h-9 px-3 text-xs font-medium inline-flex items-center gap-1.5 whitespace-nowrap shrink-0"
            >
              <FolderPlus className="w-3.5 h-3.5" aria-hidden="true" />
              Grupos
            </button>
          </FluentTooltip>
          <FluentTooltip
            text="Ejecutar ping local e internet en todos los equipos activos (Alt+R)"
            side="top"
          >
            <button
              type="button"
              onClick={() => onPollNow()}
              className="fluent-control fluent-focus h-9 px-3 text-xs font-medium inline-flex items-center gap-1.5 whitespace-nowrap shrink-0"
            >
              <RefreshCw className="w-3.5 h-3.5" aria-hidden="true" />
              Probar ahora
            </button>
          </FluentTooltip>
        </div>
      </section>

      {/* Acciones por lote cuando hay un grupo seleccionado */}
      {activeGroup && (
        <section
          aria-label={`Acciones del grupo ${activeGroup.name}`}
          className="fluent-panel px-4 py-2.5 flex flex-wrap items-center justify-between gap-2.5 text-xs animate-np-in"
        >
          <div className="min-w-0">
            <span className="font-semibold text-[var(--np-text)]">
              Grupo: {activeGroup.name}
            </span>
            <span className="ml-2 text-[var(--np-text-subtle)] tabular-nums">
              {activeGroupDevices.length} {activeGroupDevices.length === 1 ? 'equipo visible' : 'equipos visibles'}
            </span>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              onClick={() => onPollGroup(activeGroup.id)}
              className="fluent-control fluent-focus h-8 px-2.5 text-xs font-medium inline-flex items-center gap-1.5"
            >
              <RefreshCw className="w-3.5 h-3.5" aria-hidden="true" />
              Probar grupo
            </button>

            <button
              type="button"
              onClick={() => onSetGroupPaused(activeGroup.id, !allGroupPaused)}
              className="fluent-control fluent-focus h-8 px-2.5 text-xs font-medium inline-flex items-center gap-1.5"
            >
              {allGroupPaused ? (
                <>
                  <Play className="w-3.5 h-3.5" aria-hidden="true" />
                  Reanudar grupo
                </>
              ) : (
                <>
                  <Pause className="w-3.5 h-3.5" aria-hidden="true" />
                  Pausar grupo
                </>
              )}
            </button>

            {credentialProfiles.length > 0 && (
              <div className="inline-flex items-center gap-1.5">
                <select
                  value={batchProfileId || credentialProfiles[0].id}
                  onChange={(e) => setBatchProfileId(e.target.value)}
                  aria-label="Perfil de credenciales para el grupo"
                  className="fluent-control fluent-focus h-8 px-2 text-xs"
                >
                  {credentialProfiles.map((p) => (
                    <option key={p.id} value={p.id}>
                      {p.name}
                    </option>
                  ))}
                </select>
                <button
                  type="button"
                  onClick={() =>
                    onAssignProfileToGroup(
                      activeGroup.id,
                      batchProfileId || credentialProfiles[0].id,
                    )
                  }
                  className="fluent-focus h-8 px-2.5 rounded-[6px] text-xs font-medium whitespace-nowrap"
                  style={{
                    backgroundColor: 'var(--np-accent)',
                    color: 'var(--np-accent-contrast)',
                  }}
                >
                  Asignar perfil
                </button>
              </div>
            )}
          </div>
        </section>
      )}

      {/* Estado vacío o contenido (Tarjetas / Lista compacta) */}
      {devices.length === 0 ? (
        <div className="fluent-panel px-6 py-14 text-center">
          <p className="text-sm font-medium text-[var(--np-text)]">
            {summary.total === 0
              ? 'Todavía no hay equipos registrados'
              : 'Ningún equipo coincide con los filtros actuales'}
          </p>
          <p className="mt-1 text-xs text-[var(--np-text-muted)]">
            {summary.total === 0
              ? 'Añade tu primer router MikroTik, enlace UBNT, AP Wi-Fi o estación para empezar a monitorear.'
              : 'Prueba a cambiar el grupo, estado o término de búsqueda.'}
          </p>
          <div className="mt-4 flex items-center justify-center gap-2">
            {hasFilters && (
              <button
                type="button"
                onClick={onResetFilters}
                className="fluent-control fluent-focus h-9 px-4 text-xs font-medium"
              >
                Restablecer filtros
              </button>
            )}
            <button
              type="button"
              onClick={onAddDevice}
              className="fluent-focus h-9 px-4 rounded-[6px] text-xs font-medium inline-flex items-center gap-1.5 transition-colors"
              style={{
                backgroundColor: 'var(--np-accent)',
                color: 'var(--np-accent-contrast)',
              }}
            >
              <Plus className="w-3.5 h-3.5" aria-hidden="true" />
              Añadir equipo
            </button>
          </div>
        </div>
      ) : viewMode === 'table' ? (
        <section aria-label="Lista compacta de equipos" className="fluent-panel overflow-x-auto">
          <table className="w-full text-left border-collapse min-w-[780px]">
            <thead>
              <tr className="border-b border-[var(--np-border)] text-[11px] font-semibold text-[var(--np-text-muted)]">
                <th className="py-2.5 px-4">Equipo</th>
                <th className="py-2.5 px-3">IP / Método</th>
                <th className="py-2.5 px-3">Grupo</th>
                <th className="py-2.5 px-3">Estado</th>
                <th className="py-2.5 px-3 text-right">Local</th>
                <th className="py-2.5 px-3 text-right">Internet</th>
                <th className="py-2.5 px-3 text-right">Pérdida</th>
                <th className="py-2.5 px-4 text-right">Acciones</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-[var(--np-border)] text-xs">
              {devices.map((device) => {
                const isSelected = device.id === selectedDeviceId;
                const diagnosis = getDiagnosisLabel(device);
                const statusColor = getStatusColorVar(device.status);

                return (
                  <tr
                    key={device.id}
                    onClick={() => onSelectDevice(device.id)}
                    className="cursor-pointer transition-colors hover:bg-[var(--np-surface-hover)]"
                    style={{
                      backgroundColor: isSelected ? 'var(--np-accent-soft)' : undefined,
                    }}
                  >
                    <td className="py-2.5 px-4">
                      <div className="flex items-center gap-2.5 min-w-0">
                        <span
                          className="w-7 h-7 rounded-[5px] flex items-center justify-center shrink-0"
                          style={{
                            backgroundColor: 'var(--np-surface-alt)',
                            color: statusColor,
                          }}
                        >
                          <DeviceTypeIcon type={device.type} className="w-3.5 h-3.5" />
                        </span>
                        <div className="min-w-0">
                          <p className="font-medium text-[var(--np-text)] truncate">
                            {device.name}
                          </p>
                          <p className="text-[11px] text-[var(--np-text-subtle)] truncate">
                            {DEVICE_TYPE_LABELS[device.type]}
                            {diagnosis ? ` · ${diagnosis}` : ''}
                          </p>
                        </div>
                      </div>
                    </td>
                    <td className="py-2.5 px-3 font-mono tabular-nums text-[var(--np-text-muted)] whitespace-nowrap">
                      {device.host}
                      <span className="font-sans text-[11px] text-[var(--np-text-subtle)] ml-1.5">
                        {PROTOCOL_LABELS[device.protocol]}
                      </span>
                    </td>
                    <td className="py-2.5 px-3 text-[var(--np-text-muted)] whitespace-nowrap">
                      {groupNameMap.get(device.groupId) ?? 'Sin grupo'}
                    </td>
                    <td className="py-2.5 px-3 whitespace-nowrap">
                      <StatusTextIndicator status={device.status} compact />
                    </td>
                    <td
                      className="py-2.5 px-3 text-right font-mono tabular-nums whitespace-nowrap font-medium"
                      style={{
                        color:
                          device.metrics.localMs === null
                            ? 'var(--np-err)'
                            : device.metrics.localMs >= device.warnLocalMs
                              ? 'var(--np-warn)'
                              : 'var(--np-text)',
                      }}
                    >
                      {formatMs(device.metrics.localMs)}
                    </td>
                    <td
                      className="py-2.5 px-3 text-right font-mono tabular-nums whitespace-nowrap"
                      style={{
                        color: !device.supportsInternetPing
                          ? 'var(--np-text-subtle)'
                          : device.metrics.internetMs === null
                            ? 'var(--np-err)'
                            : device.metrics.internetMs >= device.warnInternetMs
                              ? 'var(--np-warn)'
                              : 'var(--np-text)',
                      }}
                    >
                      {device.supportsInternetPing ? formatMs(device.metrics.internetMs) : 'N/A'}
                    </td>
                    <td
                      className="py-2.5 px-3 text-right font-mono tabular-nums whitespace-nowrap"
                      style={{
                        color:
                          device.metrics.packetLossPct > 0
                            ? 'var(--np-err)'
                            : 'var(--np-text-muted)',
                      }}
                    >
                      {device.metrics.packetLossPct}%
                    </td>
                    <td
                      className="py-2.5 px-4 text-right whitespace-nowrap"
                      onClick={(e) => e.stopPropagation()}
                    >
                      <div className="inline-flex items-center gap-1.5">
                        <FluentTooltip text="Sondeo rápido de este equipo" side="left">
                          <button
                            type="button"
                            onClick={() => onPollNow(device.id)}
                            aria-label={`Probar ${device.name}`}
                            className="fluent-control fluent-focus w-7 h-7 inline-flex items-center justify-center"
                          >
                            <RefreshCw className="w-3.5 h-3.5" />
                          </button>
                        </FluentTooltip>
                        <FluentTooltip text="Abrir terminal SSH simulada" side="left">
                          <button
                            type="button"
                            onClick={() => onOpenTerminalForDevice(device.id)}
                            aria-label={`SSH ${device.name}`}
                            className="fluent-control fluent-focus w-7 h-7 inline-flex items-center justify-center"
                            style={{ color: 'var(--np-accent)' }}
                          >
                            <Terminal className="w-3.5 h-3.5" />
                          </button>
                        </FluentTooltip>
                      </div>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </section>
      ) : (
        <section
          aria-label="Tarjetas de equipos monitoreados"
          className={`${getCardGridClass(cardColumns)} ${cardSize === 'compact' ? 'gap-2.5' : cardSize === 'large' ? 'gap-4' : 'gap-3.5'}`}
        >
          {devices.map((device) => {
            const isSelected = device.id === selectedDeviceId;
            const groupName = groupNameMap.get(device.groupId) ?? 'Sin grupo';
            const statusColor = getStatusColorVar(device.status);
            const showWan = device.supportsInternetPing;
            const diagnosis = getDiagnosisLabel(device);
            const isCompact = cardSize === 'compact';
            const isLarge = cardSize === 'large';

            return (
              <article
                key={device.id}
                onClick={() => onSelectDevice(device.id)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter' || e.key === ' ') {
                    e.preventDefault();
                    onSelectDevice(device.id);
                  }
                }}
                tabIndex={0}
                role="button"
                aria-pressed={isSelected}
                className={`fluent-panel fluent-focus text-left cursor-pointer transition-colors hover:bg-[var(--np-surface-hover)] flex flex-col ${
                  isCompact ? 'p-3 gap-2' : isLarge ? 'p-5 gap-3.5' : 'p-4 gap-3'
                }`}
                style={{
                  borderColor: isSelected ? 'var(--np-accent)' : 'var(--np-border)',
                  boxShadow: isSelected ? '0 0 0 1px var(--np-accent)' : undefined,
                }}
              >
                {/* Encabezado */}
                <div className="flex flex-wrap items-start justify-between gap-x-2 gap-y-1.5">
                  <div className="flex items-start gap-2 min-w-0 flex-1">
                    <div
                      className={`${
                        isCompact ? 'w-7 h-7' : isLarge ? 'w-9 h-9' : 'w-8 h-8'
                      } rounded-[6px] flex items-center justify-center shrink-0 mt-0.5`}
                      style={{
                        backgroundColor: 'var(--np-surface-alt)',
                        color: statusColor,
                      }}
                    >
                      <DeviceTypeIcon
                        type={device.type}
                        className={isCompact ? 'w-3.5 h-3.5' : 'w-4 h-4'}
                      />
                    </div>
                    <div className="min-w-0">
                      <h3
                        className={`${
                          isCompact ? 'text-xs' : isLarge ? 'text-[15px]' : 'text-sm'
                        } font-semibold text-[var(--np-text)] leading-snug break-words`}
                      >
                        {device.name}
                      </h3>
                      <p className="text-[11px] text-[var(--np-text-muted)] font-mono tabular-nums leading-snug break-all mt-0.5">
                        {device.host}
                        {!isCompact && device.port > 0 ? `:${device.port}` : ''}
                      </p>
                    </div>
                  </div>
                  <StatusTextIndicator status={device.status} compact />
                </div>

                {/* Metadatos (Estándar y Amplia) */}
                {!isCompact && (
                  <div className="flex flex-wrap items-center gap-x-1.5 gap-y-0.5 text-[11px] text-[var(--np-text-subtle)]">
                    <span>{DEVICE_TYPE_LABELS[device.type]}</span>
                    {isLarge && device.model && (
                      <>
                        <span aria-hidden="true">·</span>
                        <span>{device.model}</span>
                      </>
                    )}
                    <span aria-hidden="true">·</span>
                    <span>{groupName}</span>
                    <span aria-hidden="true">·</span>
                    <span>{PROTOCOL_LABELS[device.protocol]}</span>
                    {diagnosis && (
                      <>
                        <span aria-hidden="true">·</span>
                        <span
                          className="font-medium"
                          style={{
                            color:
                              device.status === 'offline' ? 'var(--np-err)' : 'var(--np-warn)',
                          }}
                        >
                          {diagnosis}
                        </span>
                      </>
                    )}
                  </div>
                )}

                {/* Latencia local e internet */}
                <div
                  className={`grid grid-cols-2 ${
                    isCompact ? 'gap-2 pt-1.5' : 'gap-3 pt-2'
                  } border-t border-[var(--np-border)]`}
                >
                  <div>
                    <p className="text-[11px] text-[var(--np-text-muted)] truncate">
                      {isCompact ? 'Local' : 'Local (PC → equipo)'}
                    </p>
                    <p
                      className={`mt-0.5 ${
                        isCompact ? 'text-sm' : isLarge ? 'text-xl' : 'text-lg'
                      } font-semibold font-mono tabular-nums`}
                      style={{
                        color:
                          device.metrics.localMs === null
                            ? 'var(--np-err)'
                            : device.metrics.localMs >= device.warnLocalMs
                              ? 'var(--np-warn)'
                              : 'var(--np-text)',
                      }}
                    >
                      {formatMs(device.metrics.localMs)}
                    </p>
                    {isLarge && (
                      <p className="text-[10px] font-mono tabular-nums text-[var(--np-text-subtle)] mt-0.5">
                        {formatMs(device.metrics.minLocalMs)} / {formatMs(device.metrics.avgLocalMs)} / {formatMs(device.metrics.maxLocalMs)}
                      </p>
                    )}
                  </div>

                  <div>
                    <p className="text-[11px] text-[var(--np-text-muted)] truncate">
                      {isCompact
                        ? 'Internet'
                        : showWan
                          ? `Internet (${device.internetTarget})`
                          : 'Internet (remoto)'}
                    </p>
                    <p
                      className={`mt-0.5 ${
                        isCompact ? 'text-sm' : isLarge ? 'text-xl' : 'text-lg'
                      } font-semibold font-mono tabular-nums`}
                      style={{
                        color: !showWan
                          ? 'var(--np-text-subtle)'
                          : device.metrics.internetMs === null
                            ? 'var(--np-err)'
                            : device.metrics.internetMs >= device.warnInternetMs
                              ? 'var(--np-warn)'
                              : 'var(--np-text)',
                      }}
                    >
                      {showWan ? formatMs(device.metrics.internetMs) : 'N/A'}
                    </p>
                    {isLarge && showWan && (
                      <p className="text-[10px] font-mono tabular-nums text-[var(--np-text-subtle)] mt-0.5">
                        {formatMs(device.metrics.minInternetMs)} / {formatMs(device.metrics.avgInternetMs)} / {formatMs(device.metrics.maxInternetMs)}
                      </p>
                    )}
                  </div>
                </div>

                {/* Gráfico sparkline ajustado por tamaño */}
                <LatencySparkline
                  history={device.history}
                  showInternet={showWan}
                  warnLocalMs={device.warnLocalMs}
                  warnInternetMs={device.warnInternetMs}
                  height={isCompact ? 30 : isLarge ? 64 : 46}
                />

                {/* Extras exclusivos de tarjeta Amplia */}
                {isLarge && (
                  <div className="space-y-1.5 text-[11px] text-[var(--np-text-muted)]">
                    <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5 font-mono tabular-nums">
                      <span>CPU {device.metrics.cpuPct !== null ? `${device.metrics.cpuPct}%` : '—'}</span>
                      <span aria-hidden="true">·</span>
                      <span>Uptime {device.metrics.uptimeText}</span>
                    </div>
                    {device.notes && (
                      <p className="text-[11px] text-[var(--np-text-subtle)] line-clamp-2 leading-snug">
                        {device.notes}
                      </p>
                    )}
                  </div>
                )}

                {/* Pie compacto */}
                <div className="flex items-center justify-between gap-2 pt-2 border-t border-[var(--np-border)] text-[11px] text-[var(--np-text-subtle)]">
                  <div className="font-mono tabular-nums flex items-center gap-2 min-w-0 truncate">
                    {isCompact ? (
                      <>
                        {diagnosis ? (
                          <span
                            className="font-sans font-medium truncate"
                            style={{
                              color:
                                device.status === 'offline' ? 'var(--np-err)' : 'var(--np-warn)',
                            }}
                          >
                            {diagnosis}
                          </span>
                        ) : (
                          <span
                            style={{
                              color: device.metrics.packetLossPct > 0 ? 'var(--np-err)' : undefined,
                            }}
                          >
                            Pérd. {device.metrics.packetLossPct}%
                          </span>
                        )}
                      </>
                    ) : (
                      <>
                        <span>Jitter {formatMs(device.metrics.jitterMs)}</span>
                        <span aria-hidden="true">·</span>
                        <span
                          style={{
                            color: device.metrics.packetLossPct > 0 ? 'var(--np-err)' : undefined,
                          }}
                        >
                          Pérdida {device.metrics.packetLossPct}%
                        </span>
                      </>
                    )}
                  </div>

                  <FluentTooltip text="Abrir terminal SSH simulada de este equipo" side="left">
                    <button
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation();
                        onOpenTerminalForDevice(device.id);
                      }}
                      aria-label={`Abrir terminal SSH de ${device.name}`}
                      className="inline-flex items-center gap-1 text-[var(--np-accent)] hover:underline whitespace-nowrap shrink-0 font-medium"
                    >
                      <Terminal className="w-3.5 h-3.5" aria-hidden="true" />
                      SSH
                    </button>
                  </FluentTooltip>
                </div>
              </article>
            );
          })}
        </section>
      )}
    </div>
  );
}
