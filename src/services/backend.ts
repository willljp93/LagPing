import type { CSSProperties } from 'react';
import {
  AccentPresetId,
  AccentPresetOption,
  ActionResult,
  AppSettings,
  AppState,
  CardColumnsOption,
  CardSizeOption,
  CredentialMode,
  CredentialProfile,
  DashboardSummary,
  DashboardViewMode,
  DeviceFilter,
  DeviceFormInput,
  DeviceGroup,
  DeviceMetrics,
  DeviceStatus,
  DeviceType,
  EffectiveCredential,
  EventSeverity,
  ExportPayload,
  FaultMode,
  LatencySample,
  NetworkDevice,
  NetworkEvent,
  ProtocolType,
  SidebarMode,
  TerminalLine,
  TextSizeOption,
  ThemeMode,
  TopologyEdgeLayout,
  TopologyLayout,
  TopologyNodeLayout,
  WindowMaterial,
} from '../types/app';

const STORAGE_KEY = 'netpulse_state_v1';
const SCHEMA_VERSION = 2;
const MAX_HISTORY_SAMPLES = 36;
const MAX_EVENTS = 160;

// -----------------------------------------------------------------------------
// Almacén volátil en memoria de sesión para contraseñas SSH / API.
// Nunca se escribe en localStorage ni se incluye en exportaciones JSON.
// En Rust/Windows se reemplazará por Windows Credential Manager.
// -----------------------------------------------------------------------------

const sessionProfileSecrets = new Map<string, string>();
const sessionDeviceSecrets = new Map<string, string>();

// -----------------------------------------------------------------------------
// Etiquetas y opciones Fluent en español (centralizadas UI <-> Backend)
// -----------------------------------------------------------------------------

export const APP_BRAND_NAME = 'LagPing';

export const DEVICE_TYPE_LABELS: Record<DeviceType, string> = {
  wan: 'Salida WAN',
  mikrotik: 'MikroTik',
  ubnt: 'Ubiquiti (UBNT)',
  switch: 'Switch',
  ap_wifi: 'AP Wi-Fi',
  pc: 'Estación / PC',
};

export const PROTOCOL_LABELS: Record<ProtocolType, string> = {
  icmp: 'ICMP (Ping)',
  ssh: 'SSH',
  api_mikrotik: 'API RouterOS',
  api_ubnt: 'API UBNT',
};

export const STATUS_LABELS: Record<DeviceStatus, string> = {
  online: 'En línea',
  degraded: 'Latencia alta',
  offline: 'Sin respuesta',
  paused: 'En pausa',
};

export const FAULT_MODE_LABELS: Record<FaultMode, string> = {
  none: 'Operación normal',
  high_latency: 'Simular latencia alta',
  packet_loss: 'Simular pérdida de paquetes',
  offline: 'Simular caída total',
};

export const SEVERITY_LABELS: Record<EventSeverity, string> = {
  critical: 'Crítico',
  warning: 'Advertencia',
  recovery: 'Recuperado',
  info: 'Sistema',
};

export const WINDOW_MATERIAL_LABELS: Record<WindowMaterial, string> = {
  solid: 'Sólido',
  mica_soft: 'Translúcido suave',
  acrylic: 'Cristal esmerilado',
  translucent_strong: 'Translúcido intenso',
};

export const WINDOW_MATERIAL_ORDER: WindowMaterial[] = [
  'solid',
  'mica_soft',
  'acrylic',
  'translucent_strong',
];

export const SIDEBAR_MODE_LABELS: Record<SidebarMode, string> = {
  expanded: 'Expandida',
  collapsed: 'Solo iconos',
  hidden: 'Oculta',
};

export const TEXT_SIZE_LABELS: Record<TextSizeOption, string> = {
  small: 'Pequeño',
  normal: 'Normal',
  large: 'Grande',
};

export const VIEW_MODE_LABELS: Record<DashboardViewMode, string> = {
  cards: 'Tarjetas',
  table: 'Lista',
};

export const CARD_COLUMNS_OPTIONS: CardColumnsOption[] = ['auto', 2, 3, 4, 5];

export const CARD_SIZE_LABELS: Record<CardSizeOption, string> = {
  compact: 'Compacta',
  standard: 'Estándar',
  large: 'Amplia',
};

export function getCardGridClass(columns: CardColumnsOption): string {
  switch (columns) {
    case 2:
      return 'grid grid-cols-1 md:grid-cols-2';
    case 3:
      return 'grid grid-cols-1 md:grid-cols-2 xl:grid-cols-3';
    case 4:
      return 'grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4';
    case 5:
      return 'grid grid-cols-1 sm:grid-cols-2 md:grid-cols-3 xl:grid-cols-5';
    case 'auto':
    default:
      return 'grid grid-cols-1 md:grid-cols-2 2xl:grid-cols-3';
  }
}

export const ACCENT_PRESETS: AccentPresetOption[] = [
  {
    id: 'auto',
    label: 'Automático',
    lightHex: '#0067c0',
    darkHex: '#60cdff',
    lightSoft: '#e8f2fc',
    darkSoft: '#1b3547',
  },
  {
    id: 'windows_blue',
    label: 'Azul Windows',
    lightHex: '#0067c0',
    darkHex: '#60cdff',
    lightSoft: '#e6f1fb',
    darkSoft: '#1a3448',
  },
  {
    id: 'copper',
    label: 'Cobre',
    lightHex: '#c05a17',
    darkHex: '#f08a42',
    lightSoft: '#fbeee5',
    darkSoft: '#3f281a',
  },
  {
    id: 'emerald',
    label: 'Esmeralda',
    lightHex: '#0f7b4f',
    darkHex: '#52d198',
    lightSoft: '#e6f5ee',
    darkSoft: '#18362a',
  },
  {
    id: 'violet',
    label: 'Violeta',
    lightHex: '#6b4cb5',
    darkHex: '#b49df7',
    lightSoft: '#f0ecfa',
    darkSoft: '#2e2547',
  },
  {
    id: 'teal',
    label: 'Turquesa',
    lightHex: '#007a87',
    darkHex: '#4cd3e0',
    lightSoft: '#e4f5f7',
    darkSoft: '#17373c',
  },
  {
    id: 'coral',
    label: 'Coral',
    lightHex: '#b83b4a',
    darkHex: '#ff8e9b',
    lightSoft: '#fcebec',
    darkSoft: '#422026',
  },
];

export const DEFAULT_PORTS: Record<ProtocolType, number> = {
  icmp: 0,
  ssh: 22,
  api_mikrotik: 8728,
  api_ubnt: 443,
};

export const INTERNET_TARGET_OPTIONS = ['1.1.1.1', '8.8.8.8', '9.9.9.9', '208.67.222.222'];
export const POLL_INTERVAL_OPTIONS = [2, 5, 10, 30];

// -----------------------------------------------------------------------------
// Motor de apariencia Fluent (acentos, materiales translúcidos y opacidad)
// -----------------------------------------------------------------------------

function hexToRgb(hex: string): { r: number; g: number; b: number } | null {
  const clean = hex.replace('#', '').trim();
  if (!/^[0-9a-fA-F]{6}$/.test(clean)) return null;
  return {
    r: parseInt(clean.slice(0, 2), 16),
    g: parseInt(clean.slice(2, 4), 16),
    b: parseInt(clean.slice(4, 6), 16),
  };
}

function getReadableContrast(hex: string): string {
  const rgb = hexToRgb(hex);
  if (!rgb) return '#ffffff';
  const lum = (0.299 * rgb.r + 0.587 * rgb.g + 0.114 * rgb.b) / 255;
  return lum > 0.58 ? '#11161d' : '#ffffff';
}

function detectSystemAccentColor(): string | null {
  if (typeof window === 'undefined' || typeof document === 'undefined') return null;
  try {
    const probe = document.createElement('span');
    probe.style.color = 'AccentColor';
    probe.style.display = 'none';
    document.body.appendChild(probe);
    const computed = window.getComputedStyle(probe).color;
    probe.remove();
    const m = /rgba?\((\d+),\s*(\d+),\s*(\d+)/.exec(computed);
    if (!m) return null;
    const [r, g, b] = [Number(m[1]), Number(m[2]), Number(m[3])];
    // Descartar valores neutros tipo negro/blanco/gris si el navegador no expone acento real
    if (Math.max(r, g, b) - Math.min(r, g, b) < 18) return null;
    const toHex = (n: number) => n.toString(16).padStart(2, '0');
    return `#${toHex(r)}${toHex(g)}${toHex(b)}`;
  } catch {
    return null;
  }
}

export function resolveAccentColors(
  presetId: AccentPresetId,
  theme: ThemeMode,
): { hex: string; soft: string; contrast: string; sourceLabel: string } {
  const preset =
    ACCENT_PRESETS.find((p) => p.id === presetId) ?? ACCENT_PRESETS[0];

  if (presetId === 'auto') {
    const sysHex = detectSystemAccentColor();
    if (sysHex) {
      const rgb = hexToRgb(sysHex);
      const soft = rgb
        ? `rgba(${rgb.r}, ${rgb.g}, ${rgb.b}, ${theme === 'dark' ? 0.2 : 0.13})`
        : theme === 'dark'
          ? preset.darkSoft
          : preset.lightSoft;
      return {
        hex: sysHex,
        soft,
        contrast: getReadableContrast(sysHex),
        sourceLabel: 'Color del sistema detectado',
      };
    }
    const fallback = theme === 'dark' ? preset.darkHex : preset.lightHex;
    return {
      hex: fallback,
      soft: theme === 'dark' ? preset.darkSoft : preset.lightSoft,
      contrast: getReadableContrast(fallback),
      sourceLabel: 'Azul Fluent de Windows (predeterminado)',
    };
  }

  const hex = theme === 'dark' ? preset.darkHex : preset.lightHex;
  return {
    hex,
    soft: theme === 'dark' ? preset.darkSoft : preset.lightSoft,
    contrast: getReadableContrast(hex),
    sourceLabel: preset.label,
  };
}

export function computeAppearanceStyle(settings: AppSettings): CSSProperties {
  const isDark = settings.theme === 'dark';
  const accent = resolveAccentColors(settings.accentPreset, settings.theme);
  const tintPct = clamp(Math.round(settings.surfaceTintPct), 10, 90);
  const overlayPct = clamp(Math.round(settings.overlayOpacityPct), 50, 100);
  const accentRgb = hexToRgb(accent.hex) ?? { r: 0, g: 103, b: 192 };

  const baseSurface = isDark ? '43, 43, 46' : '255, 255, 255';
  const baseSurfaceAlt = isDark ? '54, 54, 59' : '245, 246, 248';
  const baseMica = isDark ? '30, 30, 34' : '247, 248, 250';
  const baseOverlay = isDark ? '34, 34, 38' : '255, 255, 255';

  let surfaceAlpha = 1;
  let micaAlpha = 1;
  let blurPx = 0;
  let overlayBlurPx = 12;

  switch (settings.windowMaterial) {
    case 'solid':
      surfaceAlpha = 1;
      micaAlpha = 1;
      blurPx = 0;
      overlayBlurPx = 0;
      break;
    case 'mica_soft':
      surfaceAlpha = clamp(0.42 + (tintPct / 100) * 0.52, 0.38, 0.94);
      micaAlpha = clamp(0.36 + (tintPct / 100) * 0.48, 0.32, 0.88);
      blurPx = 10;
      overlayBlurPx = 14;
      break;
    case 'acrylic':
      surfaceAlpha = clamp(0.28 + (tintPct / 100) * 0.55, 0.28, 0.86);
      micaAlpha = clamp(0.24 + (tintPct / 100) * 0.5, 0.22, 0.78);
      blurPx = 22;
      overlayBlurPx = 24;
      break;
    case 'translucent_strong':
      surfaceAlpha = clamp(0.18 + (tintPct / 100) * 0.46, 0.16, 0.68);
      micaAlpha = clamp(0.14 + (tintPct / 100) * 0.4, 0.12, 0.58);
      blurPx = 14;
      overlayBlurPx = 18;
      break;
  }

  if (settings.highContrast) {
    surfaceAlpha = Math.max(surfaceAlpha, 0.92);
    micaAlpha = Math.max(micaAlpha, 0.9);
  }

  const overlayAlpha = settings.highContrast
    ? 0.98
    : settings.windowMaterial === 'solid'
      ? clamp(overlayPct / 100, 0.82, 1)
      : clamp(overlayPct / 100, 0.5, 1);

  const backdropCss =
    settings.windowMaterial === 'solid'
      ? isDark
        ? '#1c1c1e'
        : '#f2f3f6'
      : isDark
        ? `radial-gradient(circle at 12% 14%, rgba(${accentRgb.r}, ${accentRgb.g}, ${accentRgb.b}, 0.24), transparent 48%), radial-gradient(circle at 88% 82%, rgba(${accentRgb.r}, ${accentRgb.g}, ${accentRgb.b}, 0.16), transparent 52%), radial-gradient(circle at 75% 15%, rgba(120, 140, 190, 0.16), transparent 45%), #141518`
        : `radial-gradient(circle at 12% 12%, rgba(${accentRgb.r}, ${accentRgb.g}, ${accentRgb.b}, 0.17), transparent 46%), radial-gradient(circle at 86% 84%, rgba(${accentRgb.r}, ${accentRgb.g}, ${accentRgb.b}, 0.13), transparent 52%), radial-gradient(circle at 76% 18%, rgba(140, 175, 220, 0.22), transparent 48%), #e6e9ef`;

  return {
    '--np-accent': accent.hex,
    '--np-accent-soft': accent.soft,
    '--np-accent-contrast': accent.contrast,
    '--np-surface-bg': `rgba(${baseSurface}, ${surfaceAlpha.toFixed(2)})`,
    '--np-surface-alt': `rgba(${baseSurfaceAlt}, ${clamp(surfaceAlpha + 0.04, 0.18, 1).toFixed(2)})`,
    '--np-mica-bg': `rgba(${baseMica}, ${micaAlpha.toFixed(2)})`,
    '--np-overlay-bg': `rgba(${baseOverlay}, ${overlayAlpha.toFixed(2)})`,
    '--np-surface-blur': `${blurPx}px`,
    '--np-overlay-blur': `${overlayBlurPx}px`,
    background: backdropCss,
  } as CSSProperties;
}

// -----------------------------------------------------------------------------
// Credenciales en sesión y perfiles compartidos
// -----------------------------------------------------------------------------

export function setProfileSessionSecret(profileId: string, secret: string): void {
  const clean = secret.trim();
  if (!clean) {
    sessionProfileSecrets.delete(profileId);
  } else {
    sessionProfileSecrets.set(profileId, clean);
  }
}

export function hasProfileSessionSecret(profileId: string): boolean {
  return Boolean(sessionProfileSecrets.get(profileId));
}

export function setDeviceSessionSecret(deviceId: string, secret: string): void {
  const clean = secret.trim();
  if (!clean) {
    sessionDeviceSecrets.delete(deviceId);
  } else {
    sessionDeviceSecrets.set(deviceId, clean);
  }
}

export function hasDeviceSessionSecret(deviceId: string): boolean {
  return Boolean(sessionDeviceSecrets.get(deviceId));
}

export function getEffectiveCredential(
  device: NetworkDevice,
  profiles: CredentialProfile[],
): EffectiveCredential {
  if (device.credentialMode === 'shared' && device.credentialProfileId) {
    const profile = profiles.find((p) => p.id === device.credentialProfileId);
    if (profile) {
      return {
        mode: 'shared',
        profileName: profile.name,
        username: profile.username,
        hasPasswordInSession: hasProfileSessionSecret(profile.id),
      };
    }
  }
  if (device.credentialMode === 'custom') {
    return {
      mode: 'custom',
      profileName: null,
      username: device.username,
      hasPasswordInSession: hasDeviceSessionSecret(device.id),
    };
  }
  return {
    mode: 'none',
    profileName: null,
    username: device.username,
    hasPasswordInSession: false,
  };
}

export function addCredentialProfile(
  state: AppState,
  input: { name: string; username: string; notes: string; sessionPassword?: string },
): ActionResult<{ state: AppState; profile: CredentialProfile }> {
  const name = input.name.trim();
  const username = input.username.trim();
  if (!name) return { ok: false, error: 'Escribe un nombre para el perfil.' };
  if (!username) return { ok: false, error: 'El usuario SSH/API es obligatorio.' };
  if (state.credentialProfiles.some((p) => p.name.toLowerCase() === name.toLowerCase())) {
    return { ok: false, error: 'Ya existe un perfil de credenciales con ese nombre.' };
  }

  const profile: CredentialProfile = {
    id: createId('cred'),
    name,
    username,
    notes: input.notes.trim(),
  };

  if (input.sessionPassword) {
    setProfileSessionSecret(profile.id, input.sessionPassword);
  }

  return {
    ok: true,
    data: {
      profile,
      state: {
        ...state,
        credentialProfiles: [...state.credentialProfiles, profile],
      },
    },
  };
}

export function updateCredentialProfile(
  state: AppState,
  profileId: string,
  input: { name: string; username: string; notes: string; sessionPassword?: string },
): ActionResult<AppState> {
  const name = input.name.trim();
  const username = input.username.trim();
  if (!name) return { ok: false, error: 'El nombre del perfil es obligatorio.' };
  if (!username) return { ok: false, error: 'El usuario SSH/API es obligatorio.' };
  if (
    state.credentialProfiles.some(
      (p) => p.id !== profileId && p.name.toLowerCase() === name.toLowerCase(),
    )
  ) {
    return { ok: false, error: 'Ya existe otro perfil con ese nombre.' };
  }

  if (typeof input.sessionPassword === 'string' && input.sessionPassword.length > 0) {
    setProfileSessionSecret(profileId, input.sessionPassword);
  }

  return {
    ok: true,
    data: {
      ...state,
      credentialProfiles: state.credentialProfiles.map((p) =>
        p.id === profileId ? { ...p, name, username, notes: input.notes.trim() } : p,
      ),
    },
  };
}

export function deleteCredentialProfile(state: AppState, profileId: string): AppState {
  sessionProfileSecrets.delete(profileId);
  return {
    ...state,
    credentialProfiles: state.credentialProfiles.filter((p) => p.id !== profileId),
    devices: state.devices.map((d) =>
      d.credentialProfileId === profileId
        ? { ...d, credentialMode: 'none' as CredentialMode, credentialProfileId: null }
        : d,
    ),
  };
}

// -----------------------------------------------------------------------------
// Utilidades puras
// -----------------------------------------------------------------------------

function createId(prefix: string): string {
  const rand = Math.random().toString(36).slice(2, 8);
  return `${prefix}-${Date.now().toString(36)}-${rand}`;
}

function round1(value: number): number {
  return Math.round(value * 10) / 10;
}

function clamp(value: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, value));
}

function randomBetween(min: number, max: number): number {
  return min + Math.random() * (max - min);
}

export function formatMs(value: number | null): string {
  if (value === null || Number.isNaN(value)) return '—';
  if (value < 10) return `${value.toFixed(1)} ms`;
  return `${Math.round(value)} ms`;
}

export function formatTime(ts: number): string {
  return new Date(ts).toLocaleTimeString('es-ES', {
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
  });
}

export function formatDateTime(ts: number): string {
  return new Date(ts).toLocaleString('es-ES', {
    day: '2-digit',
    month: '2-digit',
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
  });
}

export function isValidHost(host: string): boolean {
  const trimmed = host.trim();
  if (!trimmed || trimmed.length > 253) return false;
  if (/\s/.test(trimmed)) return false;

  const ipv4 = /^(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})$/.exec(trimmed);
  if (ipv4) {
    return ipv4.slice(1).every((part) => {
      const n = Number(part);
      return n >= 0 && n <= 255;
    });
  }

  return /^[a-zA-Z0-9]([a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?(\.[a-zA-Z0-9]([a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?)*$/.test(
    trimmed,
  );
}

// -----------------------------------------------------------------------------
// Perfil realista de latencia por tipo de equipo
// -----------------------------------------------------------------------------

interface LatencyProfile {
  localMin: number;
  localMax: number;
  wanMin: number;
  wanMax: number;
  baseCpu: number;
}

function getProfile(type: DeviceType): LatencyProfile {
  switch (type) {
    case 'wan':
      return { localMin: 22, localMax: 34, wanMin: 24, wanMax: 36, baseCpu: 0 };
    case 'mikrotik':
      return { localMin: 0.7, localMax: 2.2, wanMin: 26, wanMax: 39, baseCpu: 18 };
    case 'switch':
      return { localMin: 0.5, localMax: 1.5, wanMin: 27, wanMax: 41, baseCpu: 11 };
    case 'ubnt':
      return { localMin: 3.4, localMax: 11.5, wanMin: 32, wanMax: 52, baseCpu: 29 };
    case 'ap_wifi':
      return { localMin: 1.8, localMax: 6.4, wanMin: 28, wanMax: 45, baseCpu: 22 };
    case 'pc':
      return { localMin: 0.8, localMax: 3.8, wanMin: 29, wanMax: 46, baseCpu: 16 };
  }
}

function computeMetricsFromHistory(
  history: LatencySample[],
  type: DeviceType,
  prev: DeviceMetrics,
  nowTs: number,
  faultMode: FaultMode,
): DeviceMetrics {
  const localValues = history.map((s) => s.localMs).filter((v): v is number => v !== null);
  const wanValues = history.map((s) => s.internetMs).filter((v): v is number => v !== null);
  const latest = history[history.length - 1];

  const avg = (arr: number[]) =>
    arr.length ? round1(arr.reduce((acc, v) => acc + v, 0) / arr.length) : null;
  const min = (arr: number[]) => (arr.length ? round1(Math.min(...arr)) : null);
  const max = (arr: number[]) => (arr.length ? round1(Math.max(...arr)) : null);

  let jitter = 0;
  if (localValues.length >= 2) {
    let diffSum = 0;
    for (let i = 1; i < localValues.length; i += 1) {
      diffSum += Math.abs(localValues[i] - localValues[i - 1]);
    }
    jitter = round1(diffSum / (localValues.length - 1));
  }

  const profile = getProfile(type);
  const nextCpu =
    type === 'wan' || faultMode === 'offline'
      ? null
      : Math.round(clamp(profile.baseCpu + randomBetween(-6, 12), 4, 96));

  return {
    localMs: latest ? latest.localMs : null,
    internetMs: latest ? latest.internetMs : null,
    jitterMs: jitter,
    packetLossPct: latest ? latest.packetLossPct : 100,
    cpuPct: nextCpu,
    uptimeText: faultMode === 'offline' ? '0m' : prev.uptimeText,
    avgLocalMs: avg(localValues),
    minLocalMs: min(localValues),
    maxLocalMs: max(localValues),
    avgInternetMs: avg(wanValues),
    minInternetMs: min(wanValues),
    maxInternetMs: max(wanValues),
    lastCheckedTs: nowTs,
  };
}

function generateSample(device: NetworkDevice, ts: number): LatencySample {
  const profile = getProfile(device.type);

  if (device.faultMode === 'offline') {
    return { ts, localMs: null, internetMs: null, packetLossPct: 100 };
  }

  if (device.faultMode === 'high_latency') {
    const localMs = round1(profile.localMax * 2.6 + randomBetween(18, 65));
    const internetMs = device.supportsInternetPing
      ? round1(device.warnInternetMs + randomBetween(45, 130))
      : null;
    const packetLossPct = Math.random() < 0.35 ? Math.round(randomBetween(5, 15)) : 0;
    return { ts, localMs, internetMs, packetLossPct };
  }

  if (device.faultMode === 'packet_loss') {
    const drop = Math.random() < 0.38;
    const localMs = drop ? null : round1(randomBetween(profile.localMin, profile.localMax * 1.9));
    const internetMs =
      device.supportsInternetPing && !drop
        ? round1(randomBetween(profile.wanMin + 12, profile.wanMax + 48))
        : null;
    const packetLossPct = drop ? 100 : Math.round(randomBetween(20, 45));
    return { ts, localMs, internetMs, packetLossPct };
  }

  const microSpike = Math.random() < 0.08 ? randomBetween(4, 14) : 0;
  const localMs = round1(randomBetween(profile.localMin, profile.localMax) + microSpike * 0.45);
  const internetMs = device.supportsInternetPing
    ? round1(randomBetween(profile.wanMin, profile.wanMax) + microSpike)
    : null;
  const packetLossPct = Math.random() < 0.05 ? 2 : 0;

  return { ts, localMs, internetMs, packetLossPct };
}

function evaluateStatus(device: NetworkDevice, latest: LatencySample): DeviceStatus {
  if (device.paused) return 'paused';
  if (latest.localMs === null || latest.packetLossPct >= 100) return 'offline';
  if (latest.packetLossPct >= 15) return 'degraded';
  if (latest.localMs >= device.warnLocalMs) return 'degraded';
  if (
    device.supportsInternetPing &&
    latest.internetMs !== null &&
    latest.internetMs >= device.warnInternetMs
  ) {
    return 'degraded';
  }
  return 'online';
}

function seedHistory(
  type: DeviceType,
  supportsInternetPing: boolean,
  faultMode: FaultMode,
  nowTs: number,
  intervalSec: number,
): LatencySample[] {
  const profile = getProfile(type);
  const samples: LatencySample[] = [];
  for (let i = MAX_HISTORY_SAMPLES - 1; i >= 0; i -= 1) {
    const ts = nowTs - i * intervalSec * 1000;
    const wave = Math.sin(i * 0.45) * 0.8;
    if (faultMode === 'offline' && i < 6) {
      samples.push({ ts, localMs: null, internetMs: null, packetLossPct: 100 });
      continue;
    }
    if (faultMode === 'high_latency' && i < 10) {
      samples.push({
        ts,
        localMs: round1(profile.localMax * 2.4 + randomBetween(20, 48)),
        internetMs: supportsInternetPing ? round1(randomBetween(115, 178)) : null,
        packetLossPct: i % 3 === 0 ? 10 : 0,
      });
      continue;
    }
    const localMs = round1(
      clamp(randomBetween(profile.localMin, profile.localMax) + wave, 0.3, 180),
    );
    const internetMs = supportsInternetPing
      ? round1(clamp(randomBetween(profile.wanMin, profile.wanMax) + wave * 3.2, 12, 320))
      : null;
    samples.push({ ts, localMs, internetMs, packetLossPct: 0 });
  }
  return samples;
}

// -----------------------------------------------------------------------------
// Datos iniciales ficticios realistas
// -----------------------------------------------------------------------------

function createSeedDevice(
  partial: Omit<NetworkDevice, 'status' | 'metrics' | 'history'> & { uptimeText: string },
  nowTs: number,
  intervalSec: number,
): NetworkDevice {
  const history = seedHistory(
    partial.type,
    partial.supportsInternetPing,
    partial.faultMode,
    nowTs,
    intervalSec,
  );
  const baseMetrics: DeviceMetrics = {
    localMs: null,
    internetMs: null,
    jitterMs: 0,
    packetLossPct: 0,
    cpuPct: null,
    uptimeText: partial.uptimeText,
    avgLocalMs: null,
    minLocalMs: null,
    maxLocalMs: null,
    avgInternetMs: null,
    minInternetMs: null,
    maxInternetMs: null,
    lastCheckedTs: nowTs,
  };
  const metrics = computeMetricsFromHistory(
    history,
    partial.type,
    baseMetrics,
    nowTs,
    partial.faultMode,
  );
  const { uptimeText: _ignored, ...rest } = partial;
  const device: NetworkDevice = {
    ...rest,
    status: 'online',
    metrics,
    history,
  };
  device.status = evaluateStatus(device, history[history.length - 1]);
  return device;
}

export function getDefaultSettings(): AppSettings {
  return {
    theme: 'dark',
    accentPreset: 'auto',
    windowMaterial: 'mica_soft',
    surfaceTintPct: 55,
    overlayOpacityPct: 90,
    sidebarMode: 'expanded',
    dashboardViewMode: 'cards',
    cardColumns: 'auto',
    cardSize: 'standard',
    textSize: 'normal',
    highContrast: false,
    pollIntervalSec: 5,
    defaultInternetTarget: '1.1.1.1',
    globalWarnLocalMs: 40,
    globalWarnInternetMs: 95,
    monitoringActive: true,
  };
}

export function createInitialState(): AppState {
  const now = Date.now();
  const settings = getDefaultSettings();

  const groups: DeviceGroup[] = [
    { id: 'grp-core', name: 'Núcleo y Enrutamiento', order: 1 },
    { id: 'grp-wisp', name: 'Enlaces UBNT', order: 2 },
    { id: 'grp-wifi', name: 'Acceso Wi-Fi', order: 3 },
    { id: 'grp-hosts', name: 'Estaciones y Servidores', order: 4 },
  ];

  const credentialProfiles: CredentialProfile[] = [
    {
      id: 'cred-mikrotik',
      name: 'RouterOS Monitoreo',
      username: 'netpulse_ro',
      notes: 'Perfil de solo lectura compartido para routers y switches MikroTik.',
    },
    {
      id: 'cred-ubnt',
      name: 'Ubiquiti airOS / UniFi',
      username: 'ubnt_ro',
      notes: 'Perfil compartido para antenas punto a punto y AP Ubiquiti.',
    },
  ];

  const devices: NetworkDevice[] = [
    createSeedDevice(
      {
        id: 'dev-wan-1',
        name: 'Cloudflare DNS (Salida WAN)',
        host: '1.1.1.1',
        type: 'wan',
        groupId: 'grp-core',
        parentId: null,
        protocol: 'icmp',
        port: 0,
        username: '',
        credentialMode: 'none',
        credentialProfileId: null,
        internetTarget: '1.1.1.1',
        supportsInternetPing: false,
        warnLocalMs: 85,
        warnInternetMs: 120,
        model: 'Referencia pública',
        firmware: 'Anycast',
        notes: 'Destino principal usado para verificar salida externa desde MikroTik y UBNT.',
        faultMode: 'none',
        paused: false,
        uptimeText: '—',
      },
      now,
      settings.pollIntervalSec,
    ),
    createSeedDevice(
      {
        id: 'dev-mk-core',
        name: 'MikroTik Core CCR',
        host: '192.168.88.1',
        type: 'mikrotik',
        groupId: 'grp-core',
        parentId: 'dev-wan-1',
        protocol: 'ssh',
        port: 22,
        username: 'netpulse_ro',
        credentialMode: 'shared',
        credentialProfileId: 'cred-mikrotik',
        internetTarget: '1.1.1.1',
        supportsInternetPing: true,
        warnLocalMs: 15,
        warnInternetMs: 85,
        model: 'CCR2004-16G-2S+',
        firmware: 'RouterOS 7.16.1',
        notes: 'Router de borde principal. Ejecuta ping remoto hacia 1.1.1.1 por SSH.',
        faultMode: 'none',
        paused: false,
        uptimeText: '42d 11h 18m',
      },
      now,
      settings.pollIntervalSec,
    ),
    createSeedDevice(
      {
        id: 'dev-sw-main',
        name: 'Switch Principal Rack A',
        host: '192.168.88.2',
        type: 'switch',
        groupId: 'grp-core',
        parentId: 'dev-mk-core',
        protocol: 'api_mikrotik',
        port: 8728,
        username: 'netpulse_ro',
        credentialMode: 'shared',
        credentialProfileId: 'cred-mikrotik',
        internetTarget: '8.8.8.8',
        supportsInternetPing: true,
        warnLocalMs: 12,
        warnInternetMs: 90,
        model: 'CRS326-24G-2S+RM',
        firmware: 'RouterOS 7.15.3',
        notes: 'Distribuye troncales hacia enlaces exteriores, AP Wi-Fi y estaciones.',
        faultMode: 'none',
        paused: false,
        uptimeText: '64d 03h 52m',
      },
      now,
      settings.pollIntervalSec,
    ),
    createSeedDevice(
      {
        id: 'dev-ubnt-torre',
        name: 'UBNT PtP Torre Norte',
        host: '10.10.20.11',
        type: 'ubnt',
        groupId: 'grp-wisp',
        parentId: 'dev-mk-core',
        protocol: 'api_ubnt',
        port: 443,
        username: 'ubnt_ro',
        credentialMode: 'shared',
        credentialProfileId: 'cred-ubnt',
        internetTarget: '1.1.1.1',
        supportsInternetPing: true,
        warnLocalMs: 25,
        warnInternetMs: 95,
        model: 'LiteBeam 5AC Gen2',
        firmware: 'airOS WA.v8.7.11',
        notes: 'Enlace troncal punto a punto hacia edificio anexo (señal -58 dBm).',
        faultMode: 'none',
        paused: false,
        uptimeText: '19d 21h 04m',
      },
      now,
      settings.pollIntervalSec,
    ),
    createSeedDevice(
      {
        id: 'dev-ubnt-sur',
        name: 'UBNT Enlace Almacén Sur',
        host: '10.10.20.14',
        type: 'ubnt',
        groupId: 'grp-wisp',
        parentId: 'dev-ubnt-torre',
        protocol: 'ssh',
        port: 22,
        username: 'ubnt_ro',
        credentialMode: 'shared',
        credentialProfileId: 'cred-ubnt',
        internetTarget: '8.8.8.8',
        supportsInternetPing: true,
        warnLocalMs: 28,
        warnInternetMs: 95,
        model: 'NanoStation 5AC Loco',
        firmware: 'airOS WA.v8.7.11',
        notes: 'Estación receptora con interferencia moderada en horas pico.',
        faultMode: 'high_latency',
        paused: false,
        uptimeText: '7d 09h 31m',
      },
      now,
      settings.pollIntervalSec,
    ),
    createSeedDevice(
      {
        id: 'dev-ap-oficina',
        name: 'AP Wi-Fi Oficina Central',
        host: '192.168.88.21',
        type: 'ap_wifi',
        groupId: 'grp-wifi',
        parentId: 'dev-sw-main',
        protocol: 'api_ubnt',
        port: 443,
        username: 'ubnt_ro',
        credentialMode: 'shared',
        credentialProfileId: 'cred-ubnt',
        internetTarget: '1.1.1.1',
        supportsInternetPing: true,
        warnLocalMs: 20,
        warnInternetMs: 90,
        model: 'UniFi U6 Pro',
        firmware: '6.6.73',
        notes: 'Cobertura principal 2.4/5 GHz en planta baja.',
        faultMode: 'none',
        paused: false,
        uptimeText: '31d 14h 22m',
      },
      now,
      settings.pollIntervalSec,
    ),
    createSeedDevice(
      {
        id: 'dev-ap-patio',
        name: 'AP Wi-Fi Terraza / Patio',
        host: '192.168.88.22',
        type: 'ap_wifi',
        groupId: 'grp-wifi',
        parentId: 'dev-sw-main',
        protocol: 'ssh',
        port: 22,
        username: 'netpulse_ro',
        credentialMode: 'shared',
        credentialProfileId: 'cred-mikrotik',
        internetTarget: '1.1.1.1',
        supportsInternetPing: true,
        warnLocalMs: 20,
        warnInternetMs: 90,
        model: 'MikroTik cAP ax',
        firmware: 'RouterOS 7.16.1',
        notes: 'Revisión pendiente de conector PoE exterior.',
        faultMode: 'offline',
        paused: false,
        uptimeText: '0m',
      },
      now,
      settings.pollIntervalSec,
    ),
    createSeedDevice(
      {
        id: 'dev-pc-admin',
        name: 'PC Administración',
        host: '192.168.88.105',
        type: 'pc',
        groupId: 'grp-hosts',
        parentId: 'dev-sw-main',
        protocol: 'icmp',
        port: 0,
        username: '',
        credentialMode: 'none',
        credentialProfileId: null,
        internetTarget: '1.1.1.1',
        supportsInternetPing: false,
        warnLocalMs: 25,
        warnInternetMs: 95,
        model: 'Windows 11 Pro',
        firmware: '24H2',
        notes: 'Equipo principal de escritorio desde donde se supervisa la red.',
        faultMode: 'none',
        paused: false,
        uptimeText: '3d 06h 15m',
      },
      now,
      settings.pollIntervalSec,
    ),
    createSeedDevice(
      {
        id: 'dev-srv-backup',
        name: 'Servidor Local Respaldo',
        host: '192.168.88.50',
        type: 'pc',
        groupId: 'grp-hosts',
        parentId: 'dev-sw-main',
        protocol: 'ssh',
        port: 22,
        username: 'ops',
        credentialMode: 'custom',
        credentialProfileId: null,
        internetTarget: '1.1.1.1',
        supportsInternetPing: true,
        warnLocalMs: 18,
        warnInternetMs: 90,
        model: 'Debian 12 LTS',
        firmware: 'Kernel 6.1',
        notes: 'Almacena copias de configuración exportadas de RouterOS.',
        faultMode: 'none',
        paused: false,
        uptimeText: '118d 02h 47m',
      },
      now,
      settings.pollIntervalSec,
    ),
  ];

  const events: NetworkEvent[] = [
    {
      id: createId('evt'),
      deviceId: 'dev-ap-patio',
      deviceName: 'AP Wi-Fi Terraza / Patio',
      severity: 'critical',
      title: 'Sin respuesta del equipo',
      detail: 'No responde por SSH ni ICMP en 192.168.88.22 (100% pérdida de paquetes).',
      localMs: null,
      internetMs: null,
      ts: now - 1000 * 48,
      read: false,
    },
    {
      id: createId('evt'),
      deviceId: 'dev-ubnt-sur',
      deviceName: 'UBNT Enlace Almacén Sur',
      severity: 'warning',
      title: 'Latencia elevada hacia internet',
      detail: 'Ping remoto desde 10.10.20.14 a 8.8.8.8 superó el umbral de 95 ms.',
      localMs: 36.4,
      internetMs: 142.8,
      ts: now - 1000 * 140,
      read: false,
    },
    {
      id: createId('evt'),
      deviceId: 'dev-mk-core',
      deviceName: 'MikroTik Core CCR',
      severity: 'recovery',
      title: 'Salida WAN estabilizada',
      detail: 'La latencia hacia 1.1.1.1 descendió a rango normal (31.2 ms).',
      localMs: 1.2,
      internetMs: 31.2,
      ts: now - 1000 * 640,
      read: true,
    },
    {
      id: createId('evt'),
      deviceId: null,
      deviceName: 'Sistema',
      severity: 'info',
      title: 'Monitoreo local iniciado',
      detail: 'Se cargaron 9 equipos y 2 perfiles compartidos de credenciales.',
      localMs: null,
      internetMs: null,
      ts: now - 1000 * 900,
      read: true,
    },
  ];

  return {
    schemaVersion: SCHEMA_VERSION,
    devices,
    groups,
    credentialProfiles,
    events,
    settings,
  };
}

// -----------------------------------------------------------------------------
// Persistencia local (localStorage) — con migración transparente desde v1
// -----------------------------------------------------------------------------

function normalizeSettings(raw?: Partial<AppSettings>): AppSettings {
  const defaults = getDefaultSettings();
  const validMaterials = new Set<WindowMaterial>(WINDOW_MATERIAL_ORDER);
  const validAccents = new Set<AccentPresetId>(ACCENT_PRESETS.map((p) => p.id));
  const validSidebars = new Set<SidebarMode>(['expanded', 'collapsed', 'hidden']);

  return {
    theme: raw?.theme === 'light' || raw?.theme === 'dark' ? raw.theme : defaults.theme,
    accentPreset:
      raw?.accentPreset && validAccents.has(raw.accentPreset)
        ? raw.accentPreset
        : defaults.accentPreset,
    windowMaterial:
      raw?.windowMaterial && validMaterials.has(raw.windowMaterial)
        ? raw.windowMaterial
        : defaults.windowMaterial,
    surfaceTintPct:
      typeof raw?.surfaceTintPct === 'number'
        ? clamp(Math.round(raw.surfaceTintPct), 10, 90)
        : defaults.surfaceTintPct,
    overlayOpacityPct:
      typeof raw?.overlayOpacityPct === 'number'
        ? clamp(Math.round(raw.overlayOpacityPct), 50, 100)
        : defaults.overlayOpacityPct,
    sidebarMode:
      raw?.sidebarMode && validSidebars.has(raw.sidebarMode)
        ? raw.sidebarMode
        : defaults.sidebarMode,
    dashboardViewMode:
      raw?.dashboardViewMode === 'cards' || raw?.dashboardViewMode === 'table'
        ? raw.dashboardViewMode
        : defaults.dashboardViewMode,
    cardColumns:
      raw?.cardColumns === 'auto' ||
      raw?.cardColumns === 2 ||
      raw?.cardColumns === 3 ||
      raw?.cardColumns === 4 ||
      raw?.cardColumns === 5
        ? raw.cardColumns
        : defaults.cardColumns,
    cardSize:
      raw?.cardSize === 'compact' ||
      raw?.cardSize === 'standard' ||
      raw?.cardSize === 'large'
        ? raw.cardSize
        : defaults.cardSize,
    textSize: (() => {
      const legacy = (raw as { densityScale?: string } | undefined)?.densityScale;
      if (raw?.textSize === 'small' || raw?.textSize === 'normal' || raw?.textSize === 'large') {
        return raw.textSize;
      }
      if (legacy === 'compact') return 'small';
      if (legacy === 'large') return 'large';
      return defaults.textSize;
    })(),
    highContrast:
      typeof raw?.highContrast === 'boolean' ? raw.highContrast : defaults.highContrast,
    pollIntervalSec:
      typeof raw?.pollIntervalSec === 'number' &&
      POLL_INTERVAL_OPTIONS.includes(raw.pollIntervalSec)
        ? raw.pollIntervalSec
        : defaults.pollIntervalSec,
    defaultInternetTarget: raw?.defaultInternetTarget || defaults.defaultInternetTarget,
    globalWarnLocalMs: Number(raw?.globalWarnLocalMs) || defaults.globalWarnLocalMs,
    globalWarnInternetMs: Number(raw?.globalWarnInternetMs) || defaults.globalWarnInternetMs,
    monitoringActive:
      typeof raw?.monitoringActive === 'boolean'
        ? raw.monitoringActive
        : defaults.monitoringActive,
  };
}

export function loadState(): AppState {
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (!raw) {
      const seeded = createInitialState();
      saveState(seeded);
      return seeded;
    }
    const parsed = JSON.parse(raw) as Partial<AppState>;
    if (!parsed || !Array.isArray(parsed.devices) || !Array.isArray(parsed.groups)) {
      const seeded = createInitialState();
      saveState(seeded);
      return seeded;
    }
    const credentialProfiles: CredentialProfile[] = Array.isArray(parsed.credentialProfiles)
      ? parsed.credentialProfiles.filter(
          (p) => p && typeof p.id === 'string' && typeof p.name === 'string',
        )
      : createInitialState().credentialProfiles;

    const profileIds = new Set(credentialProfiles.map((p) => p.id));

    const devices: NetworkDevice[] = parsed.devices.map((d) => {
      const mode: CredentialMode =
        d.credentialMode === 'shared' && d.credentialProfileId && profileIds.has(d.credentialProfileId)
          ? 'shared'
          : d.credentialMode === 'custom'
            ? 'custom'
            : d.username
              ? 'custom'
              : 'none';
      return {
        ...d,
        credentialMode: mode,
        credentialProfileId: mode === 'shared' ? d.credentialProfileId ?? null : null,
      };
    });

    return {
      schemaVersion: SCHEMA_VERSION,
      devices,
      groups: parsed.groups,
      credentialProfiles,
      events: Array.isArray(parsed.events) ? parsed.events : [],
      settings: normalizeSettings(parsed.settings),
    };
  } catch {
    return createInitialState();
  }
}

export function saveState(state: AppState): void {
  try {
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(state));
  } catch {
    // Si el almacenamiento local está lleno o bloqueado, no interrumpimos la sesión.
  }
}

// -----------------------------------------------------------------------------
// Ciclo de monitoreo (sondeo local + ping remoto a internet)
// -----------------------------------------------------------------------------

export function runPollCycle(
  state: AppState,
  targetDeviceId?: string,
): { nextState: AppState; newEvents: NetworkEvent[] } {
  const now = Date.now();
  const newEvents: NetworkEvent[] = [];

  const devices = state.devices.map((device) => {
    if (targetDeviceId && device.id !== targetDeviceId) {
      return device;
    }
    if (!targetDeviceId && device.paused) {
      return device;
    }

    const prevStatus = device.status;
    const sample = generateSample(device, now);
    const history = [...device.history.slice(-(MAX_HISTORY_SAMPLES - 1)), sample];
    const metrics = computeMetricsFromHistory(
      history,
      device.type,
      device.metrics,
      now,
      device.faultMode,
    );
    const status = evaluateStatus(device, sample);

    if (prevStatus !== status && !device.paused) {
      if (status === 'offline') {
        newEvents.push({
          id: createId('evt'),
          deviceId: device.id,
          deviceName: device.name,
          severity: 'critical',
          title: 'Sin respuesta del equipo',
          detail: `${device.host} dejó de responder mediante ${PROTOCOL_LABELS[device.protocol]} (100% pérdida).`,
          localMs: null,
          internetMs: null,
          ts: now,
          read: false,
        });
      } else if (status === 'degraded') {
        const reason =
          sample.packetLossPct >= 15
            ? `Pérdida de paquetes elevada (${sample.packetLossPct}%).`
            : sample.internetMs !== null && sample.internetMs >= device.warnInternetMs
              ? `Ping remoto hacia ${device.internetTarget} elevado (${formatMs(sample.internetMs)}).`
              : `Latencia local elevada (${formatMs(sample.localMs)}).`;
        newEvents.push({
          id: createId('evt'),
          deviceId: device.id,
          deviceName: device.name,
          severity: 'warning',
          title: 'Rendimiento degradado',
          detail: `${device.host}: ${reason}`,
          localMs: sample.localMs,
          internetMs: sample.internetMs,
          ts: now,
          read: false,
        });
      } else if (status === 'online' && (prevStatus === 'offline' || prevStatus === 'degraded')) {
        newEvents.push({
          id: createId('evt'),
          deviceId: device.id,
          deviceName: device.name,
          severity: 'recovery',
          title: 'Equipo recuperado',
          detail: `${device.host} volvió a parámetros normales (local ${formatMs(sample.localMs)}${
            sample.internetMs !== null ? `, internet ${formatMs(sample.internetMs)}` : ''
          }).`,
          localMs: sample.localMs,
          internetMs: sample.internetMs,
          ts: now,
          read: false,
        });
      }
    }

    return {
      ...device,
      status,
      metrics,
      history,
    };
  });

  const events = newEvents.length
    ? [...newEvents, ...state.events].slice(0, MAX_EVENTS)
    : state.events;

  return {
    nextState: {
      ...state,
      devices,
      events,
    },
    newEvents,
  };
}

// -----------------------------------------------------------------------------
// Resumen KPI y filtrado
// -----------------------------------------------------------------------------

export function computeDashboardSummary(state: AppState): DashboardSummary {
  let online = 0;
  let degraded = 0;
  let offline = 0;
  let paused = 0;
  const localList: number[] = [];
  const internetList: number[] = [];

  for (const d of state.devices) {
    if (d.status === 'online') online += 1;
    else if (d.status === 'degraded') degraded += 1;
    else if (d.status === 'offline') offline += 1;
    else paused += 1;

    if (d.status !== 'paused' && d.metrics.localMs !== null) {
      localList.push(d.metrics.localMs);
    }
    if (d.status !== 'paused' && d.supportsInternetPing && d.metrics.internetMs !== null) {
      internetList.push(d.metrics.internetMs);
    }
  }

  const avg = (arr: number[]) =>
    arr.length ? round1(arr.reduce((acc, v) => acc + v, 0) / arr.length) : null;

  return {
    total: state.devices.length,
    online,
    degraded,
    offline,
    paused,
    avgLocalMs: avg(localList),
    avgInternetMs: avg(internetList),
    unreadEvents: state.events.filter((e) => !e.read).length,
  };
}

export function filterDevices(
  devices: NetworkDevice[],
  groups: DeviceGroup[],
  filter: DeviceFilter,
): NetworkDevice[] {
  const query = filter.search.trim().toLowerCase();
  const groupMap = new Map(groups.map((g) => [g.id, g.name.toLowerCase()]));

  return devices.filter((device) => {
    if (filter.groupId !== 'all' && device.groupId !== filter.groupId) return false;
    if (filter.status !== 'all' && device.status !== filter.status) return false;
    if (filter.type !== 'all' && device.type !== filter.type) return false;
    if (query) {
      const groupName = groupMap.get(device.groupId) ?? '';
      const haystack = [
        device.name,
        device.host,
        device.model,
        DEVICE_TYPE_LABELS[device.type],
        PROTOCOL_LABELS[device.protocol],
        groupName,
      ]
        .join(' ')
        .toLowerCase();
      if (!haystack.includes(query)) return false;
    }
    return true;
  });
}

// -----------------------------------------------------------------------------
// CRUD de equipos
// -----------------------------------------------------------------------------

export function validateDeviceInput(input: DeviceFormInput): string | null {
  if (!input.name.trim()) return 'El nombre del equipo es obligatorio.';
  if (input.name.trim().length > 64) return 'El nombre no puede superar los 64 caracteres.';
  if (!isValidHost(input.host)) return 'Introduce una dirección IP o dominio válido.';
  if (input.protocol !== 'icmp' && (input.port < 1 || input.port > 65535)) {
    return 'El puerto debe estar entre 1 y 65535.';
  }
  if (input.credentialMode === 'shared' && !input.credentialProfileId) {
    return 'Selecciona un perfil de credenciales compartido o cambia de modo.';
  }
  if (input.credentialMode === 'custom' && !input.username.trim()) {
    return 'Indica el usuario SSH/API para las credenciales propias.';
  }
  if (input.supportsInternetPing && !isValidHost(input.internetTarget)) {
    return 'El destino de ping a internet no es válido.';
  }
  if (input.warnLocalMs < 1 || input.warnInternetMs < 1) {
    return 'Los umbrales de advertencia deben ser mayores que 0 ms.';
  }
  return null;
}

export function addDevice(
  state: AppState,
  input: DeviceFormInput,
): ActionResult<{ state: AppState; device: NetworkDevice }> {
  const err = validateDeviceInput(input);
  if (err) return { ok: false, error: err };

  const now = Date.now();
  const groupExists = state.groups.some((g) => g.id === input.groupId);
  const groupId = groupExists ? input.groupId : state.groups[0]?.id ?? 'grp-core';

  const sharedProfile =
    input.credentialMode === 'shared'
      ? state.credentialProfiles.find((p) => p.id === input.credentialProfileId)
      : undefined;

  const device = createSeedDevice(
    {
      id: createId('dev'),
      name: input.name.trim(),
      host: input.host.trim(),
      type: input.type,
      groupId,
      parentId: input.parentId || null,
      protocol: input.protocol,
      port: input.protocol === 'icmp' ? 0 : Math.round(input.port),
      username: sharedProfile ? sharedProfile.username : input.username.trim(),
      credentialMode: sharedProfile ? 'shared' : input.credentialMode,
      credentialProfileId: sharedProfile ? sharedProfile.id : null,
      internetTarget: input.internetTarget.trim() || state.settings.defaultInternetTarget,
      supportsInternetPing: input.supportsInternetPing,
      warnLocalMs: Math.round(input.warnLocalMs),
      warnInternetMs: Math.round(input.warnInternetMs),
      model: input.model.trim() || DEVICE_TYPE_LABELS[input.type],
      firmware:
        input.type === 'mikrotik'
          ? 'RouterOS 7.x'
          : input.type === 'ubnt'
            ? 'airOS 8.x'
            : 'Estándar',
      notes: input.notes.trim(),
      faultMode: 'none',
      paused: false,
      uptimeText: '0d 00h 01m',
    },
    now,
    state.settings.pollIntervalSec,
  );

  if (input.credentialMode === 'custom' && input.sessionPassword) {
    setDeviceSessionSecret(device.id, input.sessionPassword);
  }

  const event: NetworkEvent = {
    id: createId('evt'),
    deviceId: device.id,
    deviceName: device.name,
    severity: 'info',
    title: 'Equipo añadido',
    detail: `Se registró ${device.host} (${DEVICE_TYPE_LABELS[device.type]} · ${PROTOCOL_LABELS[device.protocol]}).`,
    localMs: device.metrics.localMs,
    internetMs: device.metrics.internetMs,
    ts: now,
    read: true,
  };

  return {
    ok: true,
    data: {
      device,
      state: {
        ...state,
        devices: [...state.devices, device],
        events: [event, ...state.events].slice(0, MAX_EVENTS),
      },
    },
  };
}

export function updateDevice(
  state: AppState,
  deviceId: string,
  input: DeviceFormInput,
): ActionResult<AppState> {
  const err = validateDeviceInput(input);
  if (err) return { ok: false, error: err };

  const exists = state.devices.some((d) => d.id === deviceId);
  if (!exists) return { ok: false, error: 'El equipo ya no existe.' };

  const safeParent = input.parentId === deviceId ? null : input.parentId || null;
  const sharedProfile =
    input.credentialMode === 'shared'
      ? state.credentialProfiles.find((p) => p.id === input.credentialProfileId)
      : undefined;

  if (input.credentialMode === 'custom' && input.sessionPassword) {
    setDeviceSessionSecret(deviceId, input.sessionPassword);
  } else if (input.credentialMode !== 'custom') {
    sessionDeviceSecrets.delete(deviceId);
  }

  const devices = state.devices.map((d) => {
    if (d.id !== deviceId) return d;
    const updated: NetworkDevice = {
      ...d,
      name: input.name.trim(),
      host: input.host.trim(),
      type: input.type,
      groupId: input.groupId,
      parentId: safeParent,
      protocol: input.protocol,
      port: input.protocol === 'icmp' ? 0 : Math.round(input.port),
      username: sharedProfile ? sharedProfile.username : input.username.trim(),
      credentialMode: sharedProfile ? 'shared' : input.credentialMode,
      credentialProfileId: sharedProfile ? sharedProfile.id : null,
      internetTarget: input.internetTarget.trim() || state.settings.defaultInternetTarget,
      supportsInternetPing: input.supportsInternetPing,
      warnLocalMs: Math.round(input.warnLocalMs),
      warnInternetMs: Math.round(input.warnInternetMs),
      model: input.model.trim() || DEVICE_TYPE_LABELS[input.type],
      notes: input.notes.trim(),
    };
    const latest = updated.history[updated.history.length - 1];
    if (latest) {
      updated.status = evaluateStatus(updated, latest);
    }
    return updated;
  });

  const event: NetworkEvent = {
    id: createId('evt'),
    deviceId,
    deviceName: input.name.trim(),
    severity: 'info',
    title: 'Configuración actualizada',
    detail: `Se guardaron cambios para ${input.host.trim()}.`,
    localMs: null,
    internetMs: null,
    ts: Date.now(),
    read: true,
  };

  return {
    ok: true,
    data: {
      ...state,
      devices,
      events: [event, ...state.events].slice(0, MAX_EVENTS),
    },
  };
}

export function deleteDevice(state: AppState, deviceId: string): AppState {
  const target = state.devices.find((d) => d.id === deviceId);
  if (!target) return state;
  sessionDeviceSecrets.delete(deviceId);

  const devices = state.devices
    .filter((d) => d.id !== deviceId)
    .map((d) => (d.parentId === deviceId ? { ...d, parentId: target.parentId } : d));

  const event: NetworkEvent = {
    id: createId('evt'),
    deviceId: null,
    deviceName: target.name,
    severity: 'info',
    title: 'Equipo eliminado',
    detail: `Se quitó ${target.host} del inventario de monitoreo.`,
    localMs: null,
    internetMs: null,
    ts: Date.now(),
    read: true,
  };

  return {
    ...state,
    devices,
    events: [event, ...state.events].slice(0, MAX_EVENTS),
  };
}

export function toggleDevicePaused(state: AppState, deviceId: string): AppState {
  const devices = state.devices.map((d) => {
    if (d.id !== deviceId) return d;
    const paused = !d.paused;
    const latest = d.history[d.history.length - 1];
    const next: NetworkDevice = { ...d, paused };
    next.status = paused ? 'paused' : latest ? evaluateStatus(next, latest) : 'online';
    return next;
  });
  return { ...state, devices };
}

export function setDeviceFaultMode(
  state: AppState,
  deviceId: string,
  faultMode: FaultMode,
): { nextState: AppState; newEvents: NetworkEvent[] } {
  const updatedState: AppState = {
    ...state,
    devices: state.devices.map((d) =>
      d.id === deviceId ? { ...d, faultMode, paused: false } : d,
    ),
  };
  return runPollCycle(updatedState, deviceId);
}

// -----------------------------------------------------------------------------
// CRUD de grupos
// -----------------------------------------------------------------------------

export function addGroup(
  state: AppState,
  name: string,
): ActionResult<{ state: AppState; group: DeviceGroup }> {
  const clean = name.trim();
  if (!clean) return { ok: false, error: 'Escribe un nombre para el grupo.' };
  if (clean.length > 40) return { ok: false, error: 'El nombre del grupo es muy largo.' };
  if (state.groups.some((g) => g.name.toLowerCase() === clean.toLowerCase())) {
    return { ok: false, error: 'Ya existe un grupo con ese nombre.' };
  }

  const group: DeviceGroup = {
    id: createId('grp'),
    name: clean,
    order: state.groups.length + 1,
  };
  return {
    ok: true,
    data: {
      group,
      state: { ...state, groups: [...state.groups, group] },
    },
  };
}

export function renameGroup(state: AppState, groupId: string, name: string): ActionResult<AppState> {
  const clean = name.trim();
  if (!clean) return { ok: false, error: 'El nombre del grupo no puede quedar vacío.' };
  if (state.groups.some((g) => g.id !== groupId && g.name.toLowerCase() === clean.toLowerCase())) {
    return { ok: false, error: 'Ya existe otro grupo con ese nombre.' };
  }
  return {
    ok: true,
    data: {
      ...state,
      groups: state.groups.map((g) => (g.id === groupId ? { ...g, name: clean } : g)),
    },
  };
}

export function deleteGroup(state: AppState, groupId: string): ActionResult<AppState> {
  if (state.groups.length <= 1) {
    return { ok: false, error: 'Debe quedar al menos un grupo en el sistema.' };
  }
  const remaining = state.groups.filter((g) => g.id !== groupId);
  const fallbackId = remaining[0].id;
  const devices = state.devices.map((d) =>
    d.groupId === groupId ? { ...d, groupId: fallbackId } : d,
  );
  return { ok: true, data: { ...state, groups: remaining, devices } };
}

// -----------------------------------------------------------------------------
// Diagnóstico de ruta (LAN vs WAN) y acciones por lote de grupo
// -----------------------------------------------------------------------------

export function getDiagnosisLabel(device: NetworkDevice): string | null {
  if (device.status === 'paused' || device.status === 'online') return null;
  if (device.status === 'offline' || device.metrics.localMs === null) {
    return 'Fallo LAN / enlace';
  }
  if (device.metrics.packetLossPct >= 15) {
    return `Pérdida ${device.metrics.packetLossPct}%`;
  }
  const localHigh = device.metrics.localMs >= device.warnLocalMs;
  const wanHigh =
    device.supportsInternetPing &&
    (device.metrics.internetMs === null || device.metrics.internetMs >= device.warnInternetMs);
  if (wanHigh && !localHigh) return 'Fallo WAN / ISP';
  if (localHigh && wanHigh) return 'LAN y WAN lentas';
  if (localHigh) return 'Latencia LAN alta';
  return null;
}

export function pollGroup(
  state: AppState,
  groupId: string,
): { nextState: AppState; newEvents: NetworkEvent[]; polledCount: number } {
  const targetIds = state.devices
    .filter((d) => d.groupId === groupId && !d.paused)
    .map((d) => d.id);
  let current = state;
  const allNewEvents: NetworkEvent[] = [];
  for (const id of targetIds) {
    const res = runPollCycle(current, id);
    current = res.nextState;
    allNewEvents.push(...res.newEvents);
  }
  return { nextState: current, newEvents: allNewEvents, polledCount: targetIds.length };
}

export function setGroupPaused(state: AppState, groupId: string, paused: boolean): AppState {
  const groupName = state.groups.find((g) => g.id === groupId)?.name ?? 'Grupo';
  const devices = state.devices.map((d) => {
    if (d.groupId !== groupId) return d;
    const latest = d.history[d.history.length - 1];
    const next: NetworkDevice = { ...d, paused };
    next.status = paused ? 'paused' : latest ? evaluateStatus(next, latest) : 'online';
    return next;
  });
  const event: NetworkEvent = {
    id: createId('evt'),
    deviceId: null,
    deviceName: groupName,
    severity: 'info',
    title: paused ? 'Grupo pausado' : 'Grupo reanudado',
    detail: `Se ${paused ? 'pausó' : 'reanudó'} el monitoreo de todos los equipos del grupo.`,
    localMs: null,
    internetMs: null,
    ts: Date.now(),
    read: true,
  };
  return { ...state, devices, events: [event, ...state.events].slice(0, MAX_EVENTS) };
}

export function assignProfileToGroup(
  state: AppState,
  groupId: string,
  profileId: string,
): ActionResult<{ state: AppState; updatedCount: number }> {
  const profile = state.credentialProfiles.find((p) => p.id === profileId);
  if (!profile) return { ok: false, error: 'El perfil seleccionado no existe.' };
  const groupName = state.groups.find((g) => g.id === groupId)?.name ?? 'Grupo';
  let updatedCount = 0;

  const devices = state.devices.map((d) => {
    if (d.groupId !== groupId || d.protocol === 'icmp') return d;
    updatedCount += 1;
    sessionDeviceSecrets.delete(d.id);
    return {
      ...d,
      username: profile.username,
      credentialMode: 'shared' as CredentialMode,
      credentialProfileId: profile.id,
    };
  });

  if (updatedCount === 0) {
    return { ok: false, error: 'No hay equipos SSH/API en este grupo para asignar el perfil.' };
  }

  const event: NetworkEvent = {
    id: createId('evt'),
    deviceId: null,
    deviceName: groupName,
    severity: 'info',
    title: 'Perfil asignado en lote',
    detail: `Se vinculó "${profile.name}" a ${updatedCount} equipos SSH/API.`,
    localMs: null,
    internetMs: null,
    ts: Date.now(),
    read: true,
  };

  return {
    ok: true,
    data: {
      updatedCount,
      state: { ...state, devices, events: [event, ...state.events].slice(0, MAX_EVENTS) },
    },
  };
}

// -----------------------------------------------------------------------------
// Eventos y ajustes
// -----------------------------------------------------------------------------

export function markAllEventsRead(state: AppState): AppState {
  return {
    ...state,
    events: state.events.map((e) => (e.read ? e : { ...e, read: true })),
  };
}

export function clearEvents(state: AppState): AppState {
  return {
    ...state,
    events: [],
  };
}

export function updateSettings(state: AppState, partial: Partial<AppSettings>): AppState {
  return {
    ...state,
    settings: normalizeSettings({
      ...state.settings,
      ...partial,
    }),
  };
}

export function setTheme(state: AppState, theme: ThemeMode): AppState {
  return updateSettings(state, { theme });
}

export function resetDemoData(): AppState {
  sessionProfileSecrets.clear();
  sessionDeviceSecrets.clear();
  const seeded = createInitialState();
  saveState(seeded);
  return seeded;
}

// -----------------------------------------------------------------------------
// Exportación / Importación JSON validada (sin contraseñas)
// -----------------------------------------------------------------------------

export function buildExportJson(state: AppState): string {
  const payload: ExportPayload = {
    app: APP_BRAND_NAME,
    schemaVersion: SCHEMA_VERSION,
    exportedAt: new Date().toISOString(),
    devices: state.devices,
    groups: state.groups,
    credentialProfiles: state.credentialProfiles.map(({ id, name, username, notes }) => ({
      id,
      name,
      username,
      notes,
    })),
    events: state.events,
    settings: state.settings,
  };
  return JSON.stringify(payload, null, 2);
}

export function parseImportJson(raw: string): ActionResult<AppState> {
  try {
    const parsed = JSON.parse(raw) as Partial<ExportPayload>;
    if (!parsed || typeof parsed !== 'object') {
      return { ok: false, error: 'El archivo JSON no contiene un objeto válido.' };
    }
    if (!Array.isArray(parsed.devices) || !Array.isArray(parsed.groups)) {
      return { ok: false, error: 'Faltan las listas obligatorias "devices" o "groups".' };
    }
    if (parsed.groups.length === 0) {
      return { ok: false, error: 'El archivo debe incluir al menos un grupo.' };
    }

    const validGroups: DeviceGroup[] = parsed.groups
      .filter((g) => g && typeof g.id === 'string' && typeof g.name === 'string')
      .map((g, idx) => ({
        id: g.id,
        name: g.name.trim() || `Grupo ${idx + 1}`,
        order: typeof g.order === 'number' ? g.order : idx + 1,
      }));

    if (validGroups.length === 0) {
      return { ok: false, error: 'No se encontraron grupos válidos en el JSON.' };
    }

    const validProfiles: CredentialProfile[] = Array.isArray(parsed.credentialProfiles)
      ? parsed.credentialProfiles
          .filter((p) => p && typeof p.id === 'string' && typeof p.name === 'string')
          .map((p) => ({
            id: p.id,
            name: p.name.trim(),
            username: typeof p.username === 'string' ? p.username.trim() : '',
            notes: typeof p.notes === 'string' ? p.notes.trim() : '',
          }))
      : [];

    const profileIds = new Set(validProfiles.map((p) => p.id));
    const fallbackGroup = validGroups[0].id;
    const groupIds = new Set(validGroups.map((g) => g.id));
    const now = Date.now();

    const validDevices: NetworkDevice[] = parsed.devices
      .filter((d) => d && typeof d.name === 'string' && typeof d.host === 'string')
      .map((d) => {
        const type: DeviceType =
          d.type && d.type in DEVICE_TYPE_LABELS ? d.type : 'mikrotik';
        const protocol: ProtocolType =
          d.protocol && d.protocol in PROTOCOL_LABELS ? d.protocol : 'icmp';
        const faultMode: FaultMode =
          d.faultMode && d.faultMode in FAULT_MODE_LABELS ? d.faultMode : 'none';
        const history =
          Array.isArray(d.history) && d.history.length > 0
            ? d.history.slice(-MAX_HISTORY_SAMPLES)
            : seedHistory(type, Boolean(d.supportsInternetPing), faultMode, now, 5);
        const base: DeviceMetrics = d.metrics ?? {
          localMs: null,
          internetMs: null,
          jitterMs: 0,
          packetLossPct: 0,
          cpuPct: null,
          uptimeText: '—',
          avgLocalMs: null,
          minLocalMs: null,
          maxLocalMs: null,
          avgInternetMs: null,
          minInternetMs: null,
          maxInternetMs: null,
          lastCheckedTs: now,
        };
        const credentialMode: CredentialMode =
          d.credentialMode === 'shared' &&
          d.credentialProfileId &&
          profileIds.has(d.credentialProfileId)
            ? 'shared'
            : d.credentialMode === 'custom'
              ? 'custom'
              : d.username
                ? 'custom'
                : 'none';
        const dev: NetworkDevice = {
          id: typeof d.id === 'string' && d.id ? d.id : createId('dev'),
          name: d.name.trim(),
          host: d.host.trim(),
          type,
          groupId: groupIds.has(d.groupId) ? d.groupId : fallbackGroup,
          parentId: typeof d.parentId === 'string' ? d.parentId : null,
          protocol,
          port: typeof d.port === 'number' ? d.port : DEFAULT_PORTS[protocol],
          username: typeof d.username === 'string' ? d.username : '',
          credentialMode,
          credentialProfileId: credentialMode === 'shared' ? d.credentialProfileId ?? null : null,
          internetTarget:
            typeof d.internetTarget === 'string' && d.internetTarget ? d.internetTarget : '1.1.1.1',
          supportsInternetPing: Boolean(d.supportsInternetPing),
          warnLocalMs: typeof d.warnLocalMs === 'number' ? d.warnLocalMs : 40,
          warnInternetMs: typeof d.warnInternetMs === 'number' ? d.warnInternetMs : 95,
          model: typeof d.model === 'string' ? d.model : DEVICE_TYPE_LABELS[type],
          firmware: typeof d.firmware === 'string' ? d.firmware : 'Estándar',
          notes: typeof d.notes === 'string' ? d.notes : '',
          status: 'online',
          faultMode,
          paused: Boolean(d.paused),
          metrics: computeMetricsFromHistory(history, type, base, now, faultMode),
          history,
        };
        dev.status = evaluateStatus(dev, history[history.length - 1]);
        return dev;
      });

    const settings = normalizeSettings(parsed.settings);
    const events: NetworkEvent[] = Array.isArray(parsed.events)
      ? parsed.events.slice(0, MAX_EVENTS)
      : [];

    const importedEvent: NetworkEvent = {
      id: createId('evt'),
      deviceId: null,
      deviceName: 'Sistema',
      severity: 'info',
      title: 'Respaldo JSON importado',
      detail: `Se restauraron ${validDevices.length} equipos, ${validGroups.length} grupos y ${validProfiles.length} perfiles.`,
      localMs: null,
      internetMs: null,
      ts: now,
      read: false,
    };

    return {
      ok: true,
      data: {
        schemaVersion: SCHEMA_VERSION,
        devices: validDevices,
        groups: validGroups,
        credentialProfiles: validProfiles,
        events: [importedEvent, ...events].slice(0, MAX_EVENTS),
        settings,
      },
    };
  } catch {
    return { ok: false, error: 'Formato JSON inválido o corrupto.' };
  }
}

// -----------------------------------------------------------------------------
// Layout jerárquico SVG para la vista de Topología
// -----------------------------------------------------------------------------

export function computeTopologyLayout(devices: NetworkDevice[]): TopologyLayout {
  if (devices.length === 0) {
    return { width: 920, height: 320, nodes: [], edges: [] };
  }

  const byId = new Map(devices.map((d) => [d.id, d]));
  const childrenMap = new Map<string, NetworkDevice[]>();
  const roots: NetworkDevice[] = [];

  for (const d of devices) {
    if (d.parentId && byId.has(d.parentId) && d.parentId !== d.id) {
      const list = childrenMap.get(d.parentId) ?? [];
      list.push(d);
      childrenMap.set(d.parentId, list);
    } else {
      roots.push(d);
    }
  }

  const levels: NetworkDevice[][] = [];
  const visited = new Set<string>();

  const visit = (node: NetworkDevice, depth: number) => {
    if (visited.has(node.id)) return;
    visited.add(node.id);
    if (!levels[depth]) levels[depth] = [];
    levels[depth].push(node);
    const children = childrenMap.get(node.id) ?? [];
    for (const child of children) {
      visit(child, depth + 1);
    }
  };

  for (const root of roots) visit(root, 0);
  for (const d of devices) {
    if (!visited.has(d.id)) visit(d, 0);
  }

  const nodeW = 190;
  const gapX = 28;
  const levelHeight = 132;
  const paddingX = 48;
  const paddingY = 44;

  const maxRowCount = Math.max(...levels.map((l) => l.length), 1);
  const width = Math.max(880, maxRowCount * (nodeW + gapX) - gapX + paddingX * 2);
  const height = Math.max(360, levels.length * levelHeight + paddingY * 2 - 20);

  const nodes: TopologyNodeLayout[] = [];
  const posMap = new Map<string, { x: number; y: number }>();

  levels.forEach((row, levelIdx) => {
    const rowWidth = row.length * nodeW + (row.length - 1) * gapX;
    const startX = (width - rowWidth) / 2;
    const y = paddingY + levelIdx * levelHeight;
    row.forEach((device, idx) => {
      const x = startX + idx * (nodeW + gapX);
      nodes.push({ device, x, y, level: levelIdx });
      posMap.set(device.id, { x, y });
    });
  });

  const nodeH = 74;
  const edges: TopologyEdgeLayout[] = [];
  for (const d of devices) {
    if (!d.parentId || !posMap.has(d.parentId) || !posMap.has(d.id)) continue;
    const from = posMap.get(d.parentId)!;
    const to = posMap.get(d.id)!;
    edges.push({
      fromId: d.parentId,
      toId: d.id,
      x1: from.x + nodeW / 2,
      y1: from.y + nodeH,
      x2: to.x + nodeW / 2,
      y2: to.y,
      status: d.status,
      latencyLabel: d.status === 'offline' ? 'sin resp.' : formatMs(d.metrics.localMs),
    });
  }

  return { width, height, nodes, edges };
}

// -----------------------------------------------------------------------------
// Intérprete SSH simulado (MikroTik RouterOS / UBNT airOS / Linux)
// -----------------------------------------------------------------------------

export function getQuickCommands(device: NetworkDevice): { label: string; command: string }[] {
  if (device.type === 'mikrotik' || device.type === 'switch') {
    return [
      { label: `Ping ${device.internetTarget}`, command: `/ping ${device.internetTarget} count=4` },
      { label: 'Ping 8.8.8.8', command: '/ping 8.8.8.8 count=4' },
      { label: 'Recursos CPU/RAM', command: '/system resource print' },
      { label: 'Interfaces', command: '/interface print' },
    ];
  }
  if (device.type === 'ubnt') {
    return [
      { label: `Ping ${device.internetTarget}`, command: `ping -c 4 ${device.internetTarget}` },
      { label: 'Estado enlace', command: 'mca-status' },
      { label: 'Info equipo', command: 'info' },
      { label: 'Traceroute', command: `traceroute ${device.internetTarget}` },
    ];
  }
  return [
    { label: `Ping ${device.internetTarget}`, command: `ping -c 4 ${device.internetTarget}` },
    { label: 'Ping 8.8.8.8', command: 'ping -c 4 8.8.8.8' },
    { label: 'Uptime', command: 'uptime' },
    { label: 'Traceroute', command: `traceroute ${device.internetTarget}` },
  ];
}

export function getTerminalPrompt(
  device: NetworkDevice,
  usernameOverride?: string,
): string {
  const user = usernameOverride || device.username || 'admin';
  const slug = device.name
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/(^-|-$)/g, '')
    .slice(0, 18);
  if (device.type === 'mikrotik' || device.type === 'switch') {
    return `[${user}@${slug || 'mikrotik'}] >`;
  }
  return `${user}@${slug || 'host'}:~$`;
}

export function executeTerminalCommand(
  device: NetworkDevice,
  rawCommand: string,
  usernameOverride?: string,
): TerminalLine[] {
  const ts = Date.now();
  const cmd = rawCommand.trim();
  const lines: TerminalLine[] = [
    {
      id: createId('term'),
      kind: 'command',
      text: `${getTerminalPrompt(device, usernameOverride)} ${cmd}`,
      ts,
    },
  ];

  if (!cmd) return lines;
  if (cmd === 'clear' || cmd === 'cls') return [];

  if (device.status === 'offline') {
    lines.push({
      id: createId('term'),
      kind: 'error',
      text: `ssh: connect to host ${device.host} port ${device.port || 22}: Connection timed out`,
      ts,
    });
    lines.push({
      id: createId('term'),
      kind: 'info',
      text: 'El equipo está sin respuesta. Restaura su estado en el panel del equipo para ejecutar comandos.',
      ts,
    });
    return lines;
  }

  const lower = cmd.toLowerCase();

  if (lower === 'help' || lower === '?') {
    lines.push({
      id: createId('term'),
      kind: 'output',
      text:
        device.type === 'mikrotik' || device.type === 'switch'
          ? 'Comandos disponibles: /ping <ip> count=4, /system resource print, /interface print, clear'
          : 'Comandos disponibles: ping -c 4 <ip>, traceroute <ip>, mca-status, info, uptime, clear',
      ts,
    });
    return lines;
  }

  if (lower.startsWith('/ping') || lower.startsWith('ping ')) {
    const ipMatch = /(\d{1,3}(?:\.\d{1,3}){3})/.exec(cmd);
    const target = ipMatch ? ipMatch[1] : device.internetTarget || '1.1.1.1';
    const base =
      device.metrics.internetMs ??
      (device.metrics.localMs !== null ? device.metrics.localMs + 28 : 34);
    const rows: string[] = [];
    const times: number[] = [];
    let lost = 0;

    for (let i = 0; i < 4; i += 1) {
      const drop = device.faultMode === 'packet_loss' && i === 2;
      if (drop) {
        lost += 1;
        rows.push(
          lower.startsWith('/ping')
            ? `  ${i} ${target}                                    timeout`
            : `Request timeout for icmp_seq ${i + 1}`,
        );
      } else {
        const ms = round1(clamp(base + randomBetween(-2.8, 3.6), 0.5, 420));
        times.push(ms);
        rows.push(
          lower.startsWith('/ping')
            ? `  ${i} ${target}           56  56 ${ms.toFixed(1)}ms`
            : `64 bytes from ${target}: icmp_seq=${i + 1} ttl=57 time=${ms.toFixed(1)} ms`,
        );
      }
    }

    const avg = times.length ? round1(times.reduce((a, b) => a + b, 0) / times.length) : 0;
    const min = times.length ? round1(Math.min(...times)) : 0;
    const max = times.length ? round1(Math.max(...times)) : 0;
    const lossPct = Math.round((lost / 4) * 100);

    lines.push({
      id: createId('term'),
      kind: 'output',
      text: lower.startsWith('/ping')
        ? `  SEQ HOST                                     SIZE TTL TIME       STATUS\n${rows.join('\n')}`
        : `PING ${target} (${target}): 56 data bytes\n${rows.join('\n')}`,
      ts,
    });
    lines.push({
      id: createId('term'),
      kind: lossPct > 0 ? 'error' : 'success',
      text: `sent=4 received=${4 - lost} packet-loss=${lossPct}% min-rtt=${min}ms avg-rtt=${avg}ms max-rtt=${max}ms`,
      ts,
    });
    return lines;
  }

  if (lower.includes('resource')) {
    lines.push({
      id: createId('term'),
      kind: 'output',
      text: [
        `                 uptime: ${device.metrics.uptimeText}`,
        `                version: ${device.firmware}`,
        `             board-name: ${device.model}`,
        `               cpu-load: ${device.metrics.cpuPct ?? 14}%`,
        `            free-memory: 3428.4MiB`,
        `           total-memory: 4096.0MiB`,
        `  architecture-name: arm64`,
      ].join('\n'),
      ts,
    });
    return lines;
  }

  if (lower.includes('interface')) {
    lines.push({
      id: createId('term'),
      kind: 'output',
      text: [
        'Flags: R - RUNNING; S - SLAVE',
        'Columns: NAME, TYPE, ACTUAL-MTU, RX-BYTE, TX-BYTE',
        '0 R  ether1-WAN        ether   1500   48.2 GiB   12.6 GiB',
        '1 RS ether2-Switch     ether   1500   91.4 GiB   64.1 GiB',
        '2 RS ether3-UBNT-PtP   ether   1500   22.8 GiB   18.3 GiB',
        '3 R  bridge-LAN        bridge  1500  114.2 GiB   82.4 GiB',
      ].join('\n'),
      ts,
    });
    return lines;
  }

  if (lower === 'mca-status' || lower === 'info') {
    lines.push({
      id: createId('term'),
      kind: 'output',
      text: [
        `deviceName=${device.name}`,
        `deviceIp=${device.host}`,
        `platform=${device.model}`,
        `firmware=${device.firmware}`,
        `signal=${device.faultMode === 'high_latency' ? -76 : -58}`,
        `noise=-94`,
        `ccq=${device.faultMode === 'high_latency' ? 78 : 98}`,
        `uptime=${device.metrics.uptimeText}`,
        `cpuUsage=${device.metrics.cpuPct ?? 24}%`,
      ].join('\n'),
      ts,
    });
    return lines;
  }

  if (lower.startsWith('traceroute')) {
    const ipMatch = /(\d{1,3}(?:\.\d{1,3}){3})/.exec(cmd);
    const target = ipMatch ? ipMatch[1] : device.internetTarget || '1.1.1.1';
    const hop1 = round1(device.metrics.localMs ?? 1.4);
    const hop3 = round1(device.metrics.internetMs ?? 32.5);
    lines.push({
      id: createId('term'),
      kind: 'output',
      text: [
        `traceroute to ${target}, 30 hops max`,
        ` 1  192.168.88.1 (Gateway)      ${hop1.toFixed(1)} ms  ${(hop1 + 0.2).toFixed(1)} ms`,
        ` 2  10.240.0.1 (ISP-BRAS)       ${round1(hop3 * 0.45).toFixed(1)} ms  ${round1(hop3 * 0.48).toFixed(1)} ms`,
        ` 3  172.16.254.18 (Core-IX)     ${round1(hop3 * 0.82).toFixed(1)} ms  ${round1(hop3 * 0.85).toFixed(1)} ms`,
        ` 4  ${target} (${target})        ${hop3.toFixed(1)} ms  ${(hop3 + 0.9).toFixed(1)} ms`,
      ].join('\n'),
      ts,
    });
    return lines;
  }

  if (lower === 'uptime') {
    lines.push({
      id: createId('term'),
      kind: 'output',
      text: `up ${device.metrics.uptimeText},  load average: 0.14, 0.19, 0.16`,
      ts,
    });
    return lines;
  }

  lines.push({
    id: createId('term'),
    kind: 'error',
    text: `Comando no reconocido en modo simulación: "${cmd}". Escribe "help" para ver opciones.`,
    ts,
  });
  return lines;
}

/*
 * =============================================================================
 * CONTRATO DE ACCIONES — Capa de servicio (port 1:1 a Rust + Tauri v2 / Slint)
 * =============================================================================
 * resolveAccentColors(presetId, theme) -> { hex, soft, contrast, sourceLabel }
 *   Resuelve color de acento automático de Windows (AccentColor) o preset Fluent.
 *
 * computeAppearanceStyle(settings) -> CSSProperties
 *   Calcula variables CSS dinámicas para Sólido / Translúcido suave / Cristal
 *   esmerilado / Translúcido intenso, tinte (10-90%) y opacidad flotante (50-100%).
 *
 * setProfileSessionSecret / hasProfileSessionSecret / setDeviceSessionSecret / hasDeviceSessionSecret
 *   Gestiona contraseñas únicamente en memoria de sesión (en Rust: Windows Credential Manager).
 *
 * getEffectiveCredential(device, profiles) -> EffectiveCredential
 *   Resuelve si un equipo usa un perfil compartido, credencial propia o ninguna.
 *
 * addCredentialProfile / updateCredentialProfile / deleteCredentialProfile
 *   Administra perfiles compartidos SSH/API reutilizables en múltiples equipos.
 *
 * loadState / saveState / resetDemoData
 *   Persiste estado en localStorage (sin contraseñas) con migración desde esquema v1.
 *
 * runPollCycle(state, targetDeviceId?) -> { nextState, newEvents }
 *   Ejecuta sondeo local + ping remoto (en Rust: ICMP + russh / API RouterOS v7).
 *
 * computeDashboardSummary / filterDevices
 *   Calcula KPIs de estado, latencias medias y filtrado multi-criterio.
 *
 * addDevice / updateDevice / deleteDevice / toggleDevicePaused / setDeviceFaultMode
 *   CRUD completo de equipos con soporte de perfil compartido o credencial propia.
 *
 * addGroup / renameGroup / deleteGroup
 *   Administración de grupos con reasignación segura de equipos.
 *
 * getDiagnosisLabel(device) -> string | null
 *   Clasifica fallos visibles entre LAN, WAN/ISP o pérdida elevada.
 *
 * pollGroup / setGroupPaused / assignProfileToGroup
 *   Acciones por lote sobre todos los equipos de un grupo filtrado.
 *
 * getCardGridClass(columns) -> string
 *   Calcula clases responsivas de rejilla para Auto, 2, 3, 4 y 5 columnas.
 *
 * markAllEventsRead / clearEvents / updateSettings / setTheme
 *   Gestión de alertas, tema, materiales, vista tarjetas/lista, columnas y
 *   tamaño de tarjeta, tamaño de texto (Pequeño/Normal/Grande), alto contraste,
 *   sidebar de 3 estados e intervalo de sondeo.
 *
 * buildExportJson / parseImportJson
 *   Exportación/importación JSON validada excluyendo siempre contraseñas en texto plano.
 *
 * computeTopologyLayout(devices) -> TopologyLayout
 *   Posiciones jerárquicas SVG (nodos y enlaces) desde parentId.
 *
 * getQuickCommands / getTerminalPrompt / executeTerminalCommand
 *   Pruebas rápidas y simulación SSH RouterOS / airOS / Linux.
 */
