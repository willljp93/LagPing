import { useEffect, useMemo, useRef, useState } from 'react';
import {
  Bell,
  LayoutGrid,
  Menu,
  Moon,
  PanelLeftClose,
  PanelLeftOpen,
  Pause,
  Play,
  Plus,
  Settings,
  Sun,
  Terminal,
  Network,
  X,
} from 'lucide-react';
import {
  AppSettings,
  AppState,
  DeviceFilter,
  DeviceFormInput,
  FaultMode,
  NavSection,
  NetworkDevice,
  SidebarMode,
  ToastMessage,
} from './types/app';
import {
  APP_BRAND_NAME,
  addCredentialProfile,
  addDevice,
  addGroup,
  assignProfileToGroup,
  buildExportJson,
  clearEvents,
  computeAppearanceStyle,
  computeDashboardSummary,
  deleteCredentialProfile,
  deleteDevice,
  deleteGroup,
  filterDevices,
  loadState,
  markAllEventsRead,
  parseImportJson,
  pollGroup,
  renameGroup,
  resetDemoData,
  runPollCycle,
  saveState,
  setDeviceFaultMode,
  setGroupPaused,
  setTheme,
  toggleDevicePaused,
  updateCredentialProfile,
  updateDevice,
  updateSettings,
} from './services/backend';
import { DashboardView } from './components/DashboardView';
import { TopologyView } from './components/TopologyView';
import { TerminalView } from './components/TerminalView';
import { EventsView } from './components/EventsView';
import { SettingsView } from './components/SettingsView';
import { DeviceInspector } from './components/DeviceInspector';
import { DeviceFormModal, GroupsModal } from './components/Modals';
import { FluentTooltip } from './components/FluentTooltip';
import { SystemTrayPreview } from './components/SystemTrayPreview';
import { APP_ICON_IMAGE, AppBrandIcon } from './components/AppIconPreview';

const NAV_TITLES: Record<NavSection, string> = {
  dashboard: 'Equipos',
  topology: 'Topología',
  terminal: 'Terminal SSH',
  events: 'Eventos',
  settings: 'Ajustes',
};

export default function App() {
  const [state, setState] = useState<AppState>(() => loadState());
  const [activeNav, setActiveNav] = useState<NavSection>('dashboard');
  const [mobileMenuOpen, setMobileMenuOpen] = useState(false);
  const [selectedDeviceId, setSelectedDeviceId] = useState<string | null>(null);
  const [terminalDeviceId, setTerminalDeviceId] = useState<string | null>(null);
  const [filter, setFilter] = useState<DeviceFilter>({
    search: '',
    groupId: 'all',
    status: 'all',
    type: 'all',
  });

  const [deviceModal, setDeviceModal] = useState<
    { mode: 'create' } | { mode: 'edit'; device: NetworkDevice } | null
  >(null);
  const [groupsModalOpen, setGroupsModalOpen] = useState(false);
  const [toasts, setToasts] = useState<ToastMessage[]>([]);

  const stateRef = useRef(state);
  stateRef.current = state;
  const searchInputRef = useRef<HTMLInputElement | null>(null);

  // Persistir estado (sin contraseñas) en localStorage
  useEffect(() => {
    saveState(state);
  }, [state]);

  // Aplicar tema claro/oscuro, tamaño de texto, título y favicon dinámico de LagPing
  useEffect(() => {
    const root = document.documentElement;
    if (state.settings.theme === 'dark') {
      root.classList.add('dark');
    } else {
      root.classList.remove('dark');
    }
    root.dataset.textSize = state.settings.textSize;
  }, [state.settings.theme, state.settings.textSize]);

  useEffect(() => {
    document.title = `${APP_BRAND_NAME} — Monitor de Redes`;
    let link = document.querySelector<HTMLLinkElement>("link[rel~='icon']");
    if (!link) {
      link = document.createElement('link');
      link.rel = 'icon';
      document.head.appendChild(link);
    }
    link.href = APP_ICON_IMAGE;
  }, []);

  const appearanceStyle = useMemo(
    () => computeAppearanceStyle(state.settings),
    [state.settings],
  );

  const pushToast = (toast: Omit<ToastMessage, 'id'>) => {
    const id = `toast-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`;
    setToasts((prev) => [...prev.slice(-2), { ...toast, id }]);
    window.setTimeout(() => {
      setToasts((prev) => prev.filter((t) => t.id !== id));
    }, 3800);
  };

  // Motor periódico único de sondeo
  useEffect(() => {
    if (!state.settings.monitoringActive) return;
    const ms = state.settings.pollIntervalSec * 1000;
    const timer = window.setInterval(() => {
      const { nextState, newEvents } = runPollCycle(stateRef.current);
      setState(nextState);
      for (const ev of newEvents) {
        if (ev.severity === 'critical' || ev.severity === 'recovery') {
          pushToast({
            severity: ev.severity,
            title: `${ev.deviceName}: ${ev.title}`,
            detail: ev.detail,
          });
        }
      }
    }, ms);
    return () => window.clearInterval(timer);
  }, [state.settings.monitoringActive, state.settings.pollIntervalSec]);

  // Atajos de teclado globales (Ctrl+K, Ctrl+B, Alt+R, Esc)
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      const inInput =
        target?.tagName === 'INPUT' ||
        target?.tagName === 'TEXTAREA' ||
        target?.tagName === 'SELECT';

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault();
        setActiveNav('dashboard');
        window.setTimeout(() => searchInputRef.current?.focus(), 40);
        return;
      }

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'b') {
        e.preventDefault();
        setState((prev) => {
          const next: SidebarMode =
            prev.settings.sidebarMode === 'expanded' ? 'collapsed' : 'expanded';
          return updateSettings(prev, { sidebarMode: next });
        });
        return;
      }

      if (e.altKey && e.key.toLowerCase() === 'r' && !inInput) {
        e.preventDefault();
        const { nextState, newEvents } = runPollCycle(stateRef.current);
        setState(nextState);
        pushToast({
          severity: newEvents[0]?.severity ?? 'info',
          title: newEvents[0]
            ? `${newEvents[0].deviceName}: ${newEvents[0].title}`
            : 'Sondeo general completado',
          detail: newEvents[0]?.detail,
        });
        return;
      }

      if (e.key === 'Escape') {
        setDeviceModal(null);
        setGroupsModalOpen(false);
        setSelectedDeviceId(null);
        setMobileMenuOpen(false);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, []);

  const summary = useMemo(() => computeDashboardSummary(state), [state]);
  const filteredDevices = useMemo(
    () => filterDevices(state.devices, state.groups, filter),
    [state.devices, state.groups, filter],
  );
  const selectedDevice = useMemo(
    () => state.devices.find((d) => d.id === selectedDeviceId) ?? null,
    [state.devices, selectedDeviceId],
  );
  const selectedParentName = useMemo(() => {
    if (!selectedDevice?.parentId) return null;
    return state.devices.find((d) => d.id === selectedDevice.parentId)?.name ?? null;
  }, [state.devices, selectedDevice]);

  const deviceCountByGroup = useMemo(() => {
    const map: Record<string, number> = {};
    for (const d of state.devices) {
      map[d.groupId] = (map[d.groupId] ?? 0) + 1;
    }
    return map;
  }, [state.devices]);

  const profileUsageCount = useMemo(() => {
    const map: Record<string, number> = {};
    for (const d of state.devices) {
      if (d.credentialMode === 'shared' && d.credentialProfileId) {
        map[d.credentialProfileId] = (map[d.credentialProfileId] ?? 0) + 1;
      }
    }
    return map;
  }, [state.devices]);

  // Control de sidebar en escritorio (expandida / solo iconos / oculta)
  const sidebarMode: SidebarMode = state.settings.sidebarMode;
  const isCollapsed = sidebarMode === 'collapsed';
  const isHiddenDesktop = sidebarMode === 'hidden';

  const handleToggleCollapseSidebar = () => {
    const next: SidebarMode = sidebarMode === 'collapsed' ? 'expanded' : 'collapsed';
    setState((prev) => updateSettings(prev, { sidebarMode: next }));
  };

  const handleToggleHideSidebar = () => {
    const next: SidebarMode = sidebarMode === 'hidden' ? 'expanded' : 'hidden';
    setState((prev) => updateSettings(prev, { sidebarMode: next }));
  };

  // Acciones de red y datos
  const handlePollNow = (targetDeviceId?: string) => {
    const { nextState, newEvents } = runPollCycle(state, targetDeviceId);
    setState(nextState);
    if (newEvents.length > 0) {
      const first = newEvents[0];
      pushToast({
        severity: first.severity,
        title: `${first.deviceName}: ${first.title}`,
        detail: first.detail,
      });
    } else {
      pushToast({
        severity: 'info',
        title: targetDeviceId ? 'Sondeo individual completado' : 'Sondeo general completado',
      });
    }
  };

  const handleTestAlert = () => {
    pushToast({
      severity: 'warning',
      title: 'Alerta de prueba · MikroTik Core CCR',
      detail: `Opacidad de capas flotantes actual: ${state.settings.overlayOpacityPct}%`,
    });
  };

  const handleToggleMonitoring = () => {
    const nextActive = !state.settings.monitoringActive;
    setState((prev) => updateSettings(prev, { monitoringActive: nextActive }));
    pushToast({
      severity: 'info',
      title: nextActive ? 'Monitoreo reanudado' : 'Monitoreo en pausa',
    });
  };

  const handleToggleTheme = () => {
    const next = state.settings.theme === 'dark' ? 'light' : 'dark';
    setState((prev) => setTheme(prev, next));
  };

  const handleUpdateSettings = (patch: Partial<AppSettings>) => {
    setState((prev) => updateSettings(prev, patch));
  };

  const handleCreateOrEditDevice = (input: DeviceFormInput): string | null => {
    if (deviceModal?.mode === 'edit') {
      const res = updateDevice(state, deviceModal.device.id, input);
      if (!res.ok || !res.data) return res.error ?? 'Error al actualizar.';
      setState(res.data);
      pushToast({ severity: 'info', title: `Equipo actualizado: ${input.name}` });
      return null;
    }
    const res = addDevice(state, input);
    if (!res.ok || !res.data) return res.error ?? 'Error al crear equipo.';
    setState(res.data.state);
    setSelectedDeviceId(res.data.device.id);
    pushToast({ severity: 'recovery', title: `Equipo añadido: ${res.data.device.name}` });
    return null;
  };

  const handleDeleteDevice = (deviceId: string) => {
    const target = state.devices.find((d) => d.id === deviceId);
    setState((prev) => deleteDevice(prev, deviceId));
    if (selectedDeviceId === deviceId) setSelectedDeviceId(null);
    if (terminalDeviceId === deviceId) setTerminalDeviceId(null);
    pushToast({
      severity: 'info',
      title: target ? `Eliminado: ${target.name}` : 'Equipo eliminado',
    });
  };

  const handleToggleDevicePause = (deviceId: string) => {
    setState((prev) => toggleDevicePaused(prev, deviceId));
  };

  const handleSetFaultMode = (deviceId: string, mode: FaultMode) => {
    const { nextState, newEvents } = setDeviceFaultMode(state, deviceId, mode);
    setState(nextState);
    if (newEvents[0]) {
      pushToast({
        severity: newEvents[0].severity,
        title: `${newEvents[0].deviceName}: ${newEvents[0].title}`,
        detail: newEvents[0].detail,
      });
    }
  };

  const handlePollGroup = (groupId: string) => {
    const { nextState, newEvents, polledCount } = pollGroup(state, groupId);
    setState(nextState);
    pushToast({
      severity: newEvents[0]?.severity ?? 'info',
      title: `Grupo sondeado (${polledCount} equipos)`,
      detail: newEvents[0] ? `${newEvents[0].deviceName}: ${newEvents[0].title}` : undefined,
    });
  };

  const handleSetGroupPaused = (groupId: string, paused: boolean) => {
    setState((prev) => setGroupPaused(prev, groupId, paused));
    pushToast({
      severity: 'info',
      title: paused ? 'Grupo pausado' : 'Grupo reanudado',
    });
  };

  const handleAssignProfileToGroup = (groupId: string, profileId: string) => {
    const res = assignProfileToGroup(state, groupId, profileId);
    if (!res.ok || !res.data) {
      pushToast({
        severity: 'warning',
        title: 'No se pudo asignar el perfil',
        detail: res.error,
      });
      return;
    }
    setState(res.data.state);
    pushToast({
      severity: 'recovery',
      title: `Perfil asignado a ${res.data.updatedCount} equipos`,
    });
  };

  const handleOpenTerminalForDevice = (deviceId: string) => {
    setTerminalDeviceId(deviceId);
    setActiveNav('terminal');
    setSelectedDeviceId(null);
  };

  const handleExportJson = () => {
    const json = buildExportJson(state);
    const blob = new Blob([json], { type: 'application/json;charset=utf-8' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = `lagping-respaldo-${new Date().toISOString().slice(0, 10)}.json`;
    document.body.appendChild(a);
    a.click();
    a.remove();
    URL.revokeObjectURL(url);
    pushToast({ severity: 'recovery', title: 'Respaldo JSON descargado' });
  };

  const handleImportJsonText = (raw: string) => {
    const res = parseImportJson(raw);
    if (!res.ok || !res.data) {
      pushToast({
        severity: 'critical',
        title: 'No se pudo importar JSON',
        detail: res.error,
      });
      return;
    }
    setState(res.data);
    setSelectedDeviceId(null);
    pushToast({
      severity: 'recovery',
      title: 'Respaldo importado',
      detail: `${res.data.devices.length} equipos y ${res.data.groups.length} grupos.`,
    });
  };

  const handleResetDemo = () => {
    const seeded = resetDemoData();
    setState(seeded);
    setSelectedDeviceId(null);
    pushToast({ severity: 'info', title: 'Datos de ejemplo restablecidos' });
  };

  const navItems: { id: NavSection; label: string; icon: typeof LayoutGrid; badge?: number }[] = [
    { id: 'dashboard', label: 'Equipos', icon: LayoutGrid },
    { id: 'topology', label: 'Topología', icon: Network },
    { id: 'terminal', label: 'Terminal SSH', icon: Terminal },
    { id: 'events', label: 'Eventos', icon: Bell, badge: summary.unreadEvents },
    { id: 'settings', label: 'Ajustes', icon: Settings },
  ];

  return (
    <div
      data-high-contrast={state.settings.highContrast ? 'true' : 'false'}
      className="min-h-screen h-full flex text-[var(--np-text)] transition-[background] duration-200"
      style={appearanceStyle}
    >
      {/* Fondo móvil cuando el cajón está abierto */}
      {mobileMenuOpen && (
        <div
          className="fixed inset-0 z-30 bg-black/45 lg:hidden"
          onClick={() => setMobileMenuOpen(false)}
          aria-hidden="true"
        />
      )}

      {/* Barra lateral Windows 11 NavigationView (Expandida / Solo iconos / Oculta) */}
      <aside
        aria-label="Barra lateral de navegación"
        className={`fluent-mica fixed inset-y-0 left-0 z-40 border-r flex flex-col shrink-0 transition-[transform,width] duration-150 ${
          mobileMenuOpen ? 'translate-x-0 w-[232px]' : '-translate-x-full w-[232px]'
        } ${
          isHiddenDesktop
            ? 'lg:hidden'
            : isCollapsed
              ? 'lg:static lg:translate-x-0 lg:w-[64px]'
              : 'lg:static lg:translate-x-0 lg:w-[232px]'
        }`}
        style={{ borderColor: 'var(--np-border)' }}
      >
        {/* Marca */}
        <div
          className={`h-14 border-b flex items-center ${
            isCollapsed ? 'lg:justify-center lg:px-0 px-4 justify-between' : 'px-4 justify-between'
          }`}
          style={{ borderColor: 'var(--np-border)' }}
        >
          <div className="flex items-center gap-2.5 min-w-0">
            <AppBrandIcon
              size={28}
              className="border border-white/10"
            />
            <span
              className={`text-sm font-semibold tracking-tight text-[var(--np-text)] whitespace-nowrap ${
                isCollapsed ? 'lg:hidden' : ''
              }`}
            >
              {APP_BRAND_NAME}
            </span>
          </div>

          <button
            type="button"
            onClick={() => setMobileMenuOpen(false)}
            aria-label="Cerrar navegación"
            className="lg:hidden p-1 rounded text-[var(--np-text-muted)] hover:text-[var(--np-text)]"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        {/* Enlaces principales */}
        <nav aria-label="Navegación principal" className="flex-1 p-2.5 space-y-1">
          {navItems.map((item) => {
            const Icon = item.icon;
            const active = activeNav === item.id;
            const showTooltipOnly = isCollapsed && !mobileMenuOpen;

            return (
              <FluentTooltip
                key={item.id}
                text={
                  item.badge && item.badge > 0
                    ? `${item.label} (${item.badge} sin leer)`
                    : item.label
                }
                side="right"
                disabled={!showTooltipOnly}
                className="w-full"
              >
                <button
                  type="button"
                  onClick={() => {
                    setActiveNav(item.id);
                    setMobileMenuOpen(false);
                  }}
                  aria-label={item.label}
                  className={`fluent-focus w-full h-9 rounded-[6px] text-xs font-medium flex items-center transition-colors whitespace-nowrap relative ${
                    isCollapsed ? 'lg:justify-center lg:px-0 px-3 justify-between' : 'px-3 justify-between'
                  }`}
                  style={{
                    backgroundColor: active ? 'var(--np-surface-bg)' : 'transparent',
                    color: active ? 'var(--np-text)' : 'var(--np-text-muted)',
                    border: active ? '1px solid var(--np-border)' : '1px solid transparent',
                  }}
                >
                  <span className="inline-flex items-center gap-2.5">
                    <Icon
                      className="w-4 h-4 shrink-0"
                      style={{ color: active ? 'var(--np-accent)' : undefined }}
                      aria-hidden="true"
                    />
                    <span className={isCollapsed ? 'lg:hidden' : ''}>{item.label}</span>
                  </span>

                  {item.badge && item.badge > 0 ? (
                    <span
                      className={`text-[11px] font-mono tabular-nums font-semibold ${
                        isCollapsed
                          ? 'lg:absolute lg:top-1 lg:right-1.5 lg:text-[9px]'
                          : ''
                      }`}
                      style={{ color: 'var(--np-err)' }}
                    >
                      {item.badge}
                    </span>
                  ) : null}
                </button>
              </FluentTooltip>
            );
          })}
        </nav>

        {/* Controles inferiores */}
        <div
          className={`p-2.5 border-t space-y-1.5 ${isCollapsed ? 'lg:flex lg:flex-col lg:items-center' : ''}`}
          style={{ borderColor: 'var(--np-border)' }}
        >
          <FluentTooltip
            text={
              state.settings.monitoringActive
                ? `Pausar sondeo automático (cada ${state.settings.pollIntervalSec}s)`
                : 'Reanudar sondeo automático'
            }
            side={isCollapsed ? 'right' : 'top'}
            className="w-full"
          >
            <button
              type="button"
              onClick={handleToggleMonitoring}
              aria-label={state.settings.monitoringActive ? 'Pausar sondeo' : 'Reanudar sondeo'}
              className={`fluent-control fluent-focus w-full h-8 text-xs font-medium flex items-center ${
                isCollapsed ? 'lg:justify-center lg:px-0 px-3 justify-between' : 'px-3 justify-between'
              }`}
            >
              <span className="inline-flex items-center gap-2">
                {state.settings.monitoringActive ? (
                  <Pause className="w-3.5 h-3.5 text-[var(--np-accent)] shrink-0" aria-hidden="true" />
                ) : (
                  <Play className="w-3.5 h-3.5 text-[var(--np-warn)] shrink-0" aria-hidden="true" />
                )}
                <span className={isCollapsed ? 'lg:hidden' : ''}>
                  {state.settings.monitoringActive ? 'Pausar sondeo' : 'Reanudar sondeo'}
                </span>
              </span>
              <span
                className={`text-[11px] font-mono tabular-nums text-[var(--np-text-subtle)] ${
                  isCollapsed ? 'lg:hidden' : ''
                }`}
              >
                {state.settings.pollIntervalSec}s
              </span>
            </button>
          </FluentTooltip>

          <FluentTooltip
            text={state.settings.theme === 'dark' ? 'Cambiar a tema claro' : 'Cambiar a tema oscuro'}
            side={isCollapsed ? 'right' : 'top'}
            className="w-full"
          >
            <button
              type="button"
              onClick={handleToggleTheme}
              aria-label={state.settings.theme === 'dark' ? 'Tema claro' : 'Tema oscuro'}
              className={`fluent-control fluent-focus w-full h-8 text-xs font-medium flex items-center ${
                isCollapsed ? 'lg:justify-center lg:px-0 px-3 justify-start gap-2' : 'px-3 justify-start gap-2'
              }`}
            >
              {state.settings.theme === 'dark' ? (
                <Sun className="w-3.5 h-3.5 shrink-0" aria-hidden="true" />
              ) : (
                <Moon className="w-3.5 h-3.5 shrink-0" aria-hidden="true" />
              )}
              <span className={isCollapsed ? 'lg:hidden' : ''}>
                {state.settings.theme === 'dark' ? 'Tema claro' : 'Tema oscuro'}
              </span>
            </button>
          </FluentTooltip>

          <p
            className={`px-1 pt-0.5 text-[10px] text-[var(--np-text-subtle)] leading-tight ${
              isCollapsed ? 'lg:hidden' : ''
            }`}
          >
            Simulación local · Sin contraseñas guardadas
          </p>
        </div>
      </aside>

      {/* Columna principal */}
      <div className="flex-1 flex flex-col min-w-0">
        {/* Cabecera superior compacta */}
        <header
          className="fluent-mica h-14 px-3 sm:px-6 border-b flex items-center justify-between gap-3 shrink-0"
          style={{ borderColor: 'var(--np-border)' }}
        >
          <div className="flex items-center gap-2 min-w-0">
            {/* Botón drawer móvil */}
            <button
              type="button"
              onClick={() => setMobileMenuOpen(true)}
              aria-label="Abrir navegación"
              className="lg:hidden fluent-control fluent-focus w-8 h-8 inline-flex items-center justify-center shrink-0"
            >
              <Menu className="w-4 h-4" />
            </button>

            {/* Controles desktop de barra lateral: colapsar a iconos y ocultar/mostrar */}
            <div className="hidden lg:flex items-center gap-1 shrink-0">
              <FluentTooltip
                text={isHiddenDesktop ? 'Mostrar barra lateral' : 'Ocultar barra lateral'}
                side="bottom"
              >
                <button
                  type="button"
                  onClick={handleToggleHideSidebar}
                  aria-label={isHiddenDesktop ? 'Mostrar barra lateral' : 'Ocultar barra lateral'}
                  className="fluent-control fluent-focus w-8 h-8 inline-flex items-center justify-center"
                >
                  <Menu className="w-4 h-4" />
                </button>
              </FluentTooltip>

              {!isHiddenDesktop && (
                <FluentTooltip
                  text={
                    isCollapsed
                      ? 'Expandir barra lateral con etiquetas'
                      : 'Contraer barra lateral a solo iconos'
                  }
                  side="bottom"
                >
                  <button
                    type="button"
                    onClick={handleToggleCollapseSidebar}
                    aria-label={
                      isCollapsed ? 'Expandir barra lateral' : 'Contraer barra lateral'
                    }
                    className="fluent-control fluent-focus w-8 h-8 inline-flex items-center justify-center"
                  >
                    {isCollapsed ? (
                      <PanelLeftOpen className="w-4 h-4" />
                    ) : (
                      <PanelLeftClose className="w-4 h-4" />
                    )}
                  </button>
                </FluentTooltip>
              )}
            </div>

            <h1 className="text-base font-semibold text-[var(--np-text)] truncate whitespace-nowrap ml-1">
              {NAV_TITLES[activeNav]}
            </h1>
            <span className="hidden sm:inline text-xs text-[var(--np-text-subtle)] whitespace-nowrap">
              · {state.settings.monitoringActive ? 'Sondeo activo' : 'En pausa'}
            </span>
          </div>

          <div className="flex items-center gap-2 shrink-0">
            <SystemTrayPreview
              summary={summary}
              monitoringActive={state.settings.monitoringActive}
              onOpenDashboard={() => setActiveNav('dashboard')}
              onOpenEvents={() => setActiveNav('events')}
              onPollNow={() => handlePollNow()}
              onToggleMonitoring={handleToggleMonitoring}
              onTestAlert={handleTestAlert}
            />

            <button
              type="button"
              onClick={() => setDeviceModal({ mode: 'create' })}
              className="fluent-focus h-8 px-3 sm:px-3.5 rounded-[6px] text-xs font-medium inline-flex items-center gap-1.5 whitespace-nowrap shrink-0 transition-colors"
              style={{
                backgroundColor: 'var(--np-accent)',
                color: 'var(--np-accent-contrast)',
              }}
            >
              <Plus className="w-3.5 h-3.5" aria-hidden="true" />
              <span className="hidden sm:inline">Añadir equipo</span>
              <span className="sm:hidden">Añadir</span>
            </button>
          </div>
        </header>

        {/* Área de contenido */}
        <main className="flex-1 overflow-y-auto px-3 sm:px-6 py-4 sm:py-5">
          {activeNav === 'dashboard' && (
            <DashboardView
              devices={filteredDevices}
              allGroups={state.groups}
              credentialProfiles={state.credentialProfiles}
              summary={summary}
              filter={filter}
              viewMode={state.settings.dashboardViewMode}
              cardColumns={state.settings.cardColumns}
              cardSize={state.settings.cardSize}
              selectedDeviceId={selectedDeviceId}
              searchInputRef={searchInputRef}
              onFilterChange={(patch) => setFilter((prev) => ({ ...prev, ...patch }))}
              onViewModeChange={(dashboardViewMode) =>
                setState((prev) => updateSettings(prev, { dashboardViewMode }))
              }
              onCardColumnsChange={(cardColumns) =>
                setState((prev) => updateSettings(prev, { cardColumns }))
              }
              onCardSizeChange={(cardSize) =>
                setState((prev) => updateSettings(prev, { cardSize }))
              }
              onResetFilters={() =>
                setFilter({ search: '', groupId: 'all', status: 'all', type: 'all' })
              }
              onSelectDevice={(id) => setSelectedDeviceId(id)}
              onOpenTerminalForDevice={handleOpenTerminalForDevice}
              onAddDevice={() => setDeviceModal({ mode: 'create' })}
              onManageGroups={() => setGroupsModalOpen(true)}
              onPollNow={(deviceId) => handlePollNow(deviceId)}
              onPollGroup={handlePollGroup}
              onSetGroupPaused={handleSetGroupPaused}
              onAssignProfileToGroup={handleAssignProfileToGroup}
            />
          )}

          {activeNav === 'topology' && (
            <TopologyView
              devices={state.devices}
              groups={state.groups}
              selectedDeviceId={selectedDeviceId}
              onSelectDevice={(id) => setSelectedDeviceId(id)}
            />
          )}

          {activeNav === 'terminal' && (
            <TerminalView
              devices={state.devices}
              credentialProfiles={state.credentialProfiles}
              activeDeviceId={terminalDeviceId}
              onChangeDevice={(id) => setTerminalDeviceId(id)}
            />
          )}

          {activeNav === 'events' && (
            <EventsView
              events={state.events}
              onMarkAllRead={() => setState((prev) => markAllEventsRead(prev))}
              onClearEvents={() => setState((prev) => clearEvents(prev))}
              onSelectDevice={(id) => {
                setSelectedDeviceId(id);
                setActiveNav('dashboard');
              }}
            />
          )}

          {activeNav === 'settings' && (
            <SettingsView
              settings={state.settings}
              deviceCount={state.devices.length}
              groupCount={state.groups.length}
              credentialProfiles={state.credentialProfiles}
              profileUsageCount={profileUsageCount}
              onUpdateSettings={handleUpdateSettings}
              onTestAlert={handleTestAlert}
              onAddCredentialProfile={(input) => {
                const res = addCredentialProfile(state, input);
                if (!res.ok || !res.data) return res.error ?? 'Error al crear perfil.';
                setState(res.data.state);
                pushToast({
                  severity: 'recovery',
                  title: `Perfil creado: ${res.data.profile.name}`,
                });
                return null;
              }}
              onUpdateCredentialProfile={(profileId, input) => {
                const res = updateCredentialProfile(state, profileId, input);
                if (!res.ok || !res.data) return res.error ?? 'Error al actualizar perfil.';
                setState(res.data);
                pushToast({ severity: 'info', title: `Perfil actualizado: ${input.name}` });
                return null;
              }}
              onDeleteCredentialProfile={(profileId) => {
                setState((prev) => deleteCredentialProfile(prev, profileId));
                pushToast({ severity: 'info', title: 'Perfil de credenciales eliminado' });
              }}
              onExportJson={handleExportJson}
              onImportJsonText={handleImportJsonText}
              onResetDemo={handleResetDemo}
            />
          )}
        </main>
      </div>

      {/* Panel lateral de inspección */}
      {selectedDevice && (
        <DeviceInspector
          device={selectedDevice}
          groups={state.groups}
          credentialProfiles={state.credentialProfiles}
          parentName={selectedParentName}
          onClose={() => setSelectedDeviceId(null)}
          onPingNow={(id) => handlePollNow(id)}
          onTogglePause={handleToggleDevicePause}
          onSetFaultMode={handleSetFaultMode}
          onOpenTerminal={handleOpenTerminalForDevice}
          onEdit={(device) => setDeviceModal({ mode: 'edit', device })}
          onDelete={handleDeleteDevice}
        />
      )}

      {/* Diálogo crear/editar equipo */}
      {deviceModal && (
        <DeviceFormModal
          mode={deviceModal.mode}
          initialDevice={deviceModal.mode === 'edit' ? deviceModal.device : undefined}
          groups={state.groups}
          credentialProfiles={state.credentialProfiles}
          allDevices={state.devices}
          defaultInternetTarget={state.settings.defaultInternetTarget}
          defaultWarnLocalMs={state.settings.globalWarnLocalMs}
          defaultWarnInternetMs={state.settings.globalWarnInternetMs}
          onClose={() => setDeviceModal(null)}
          onSubmit={handleCreateOrEditDevice}
        />
      )}

      {/* Diálogo de grupos */}
      {groupsModalOpen && (
        <GroupsModal
          groups={state.groups}
          deviceCountByGroup={deviceCountByGroup}
          onClose={() => setGroupsModalOpen(false)}
          onAddGroup={(name) => {
            const res = addGroup(state, name);
            if (!res.ok || !res.data) return res.error ?? 'Error al crear grupo.';
            setState(res.data.state);
            return null;
          }}
          onRenameGroup={(groupId, name) => {
            const res = renameGroup(state, groupId, name);
            if (!res.ok || !res.data) return res.error ?? 'Error al renombrar.';
            setState(res.data);
            return null;
          }}
          onDeleteGroup={(groupId) => {
            const res = deleteGroup(state, groupId);
            if (!res.ok || !res.data) return res.error ?? 'Error al eliminar.';
            setState(res.data);
            return null;
          }}
        />
      )}

      {/* Notificaciones flotantes (respetan la opacidad de capas flotantes) */}
      {toasts.length > 0 && (
        <div
          aria-live="polite"
          className="fixed bottom-4 right-4 z-50 flex flex-col gap-2 w-full max-w-xs pointer-events-none"
        >
          {toasts.map((toast) => (
            <div
              key={toast.id}
              className="fluent-overlay rounded-[8px] px-3.5 py-2.5 shadow-xl pointer-events-auto animate-np-in"
              style={{
                borderColor:
                  toast.severity === 'critical'
                    ? 'var(--np-err)'
                    : toast.severity === 'warning'
                      ? 'var(--np-warn)'
                      : toast.severity === 'recovery'
                        ? 'var(--np-ok)'
                        : 'var(--np-border-strong)',
              }}
            >
              <p className="text-xs font-semibold text-[var(--np-text)]">{toast.title}</p>
              {toast.detail && (
                <p className="text-[11px] text-[var(--np-text-muted)] mt-0.5 line-clamp-2">
                  {toast.detail}
                </p>
              )}
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
