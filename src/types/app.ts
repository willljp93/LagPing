// Tipos planos compatibles 1:1 con structs y enums de Rust (Tauri / Slint)

export type DeviceType = 'wan' | 'mikrotik' | 'ubnt' | 'switch' | 'ap_wifi' | 'pc';

export type ProtocolType = 'icmp' | 'ssh' | 'api_mikrotik' | 'api_ubnt';

export type DeviceStatus = 'online' | 'degraded' | 'offline' | 'paused';

export type FaultMode = 'none' | 'high_latency' | 'packet_loss' | 'offline';

export type EventSeverity = 'critical' | 'warning' | 'recovery' | 'info';

export type NavSection = 'dashboard' | 'topology' | 'terminal' | 'events' | 'settings';

export type ThemeMode = 'light' | 'dark';

export type WindowMaterial = 'solid' | 'mica_soft' | 'acrylic' | 'translucent_strong';

export type AccentPresetId =
  | 'auto'
  | 'windows_blue'
  | 'copper'
  | 'emerald'
  | 'violet'
  | 'teal'
  | 'coral';

export type SidebarMode = 'expanded' | 'collapsed' | 'hidden';

export type DashboardViewMode = 'cards' | 'table';

export type TextSizeOption = 'small' | 'normal' | 'large';

export type CardColumnsOption = 'auto' | 2 | 3 | 4 | 5;

export type CardSizeOption = 'compact' | 'standard' | 'large';

export type CredentialMode = 'none' | 'shared' | 'custom';

/** Solo metadatos seguros; la contraseña vive únicamente en memoria de sesión. */
export interface CredentialProfile {
  id: string;
  name: string;
  username: string;
  notes: string;
}

export interface LatencySample {
  ts: number;
  localMs: number | null;
  internetMs: number | null;
  packetLossPct: number;
}

export interface DeviceMetrics {
  localMs: number | null;
  internetMs: number | null;
  jitterMs: number;
  packetLossPct: number;
  cpuPct: number | null;
  uptimeText: string;
  avgLocalMs: number | null;
  minLocalMs: number | null;
  maxLocalMs: number | null;
  avgInternetMs: number | null;
  minInternetMs: number | null;
  maxInternetMs: number | null;
  lastCheckedTs: number;
}

export interface NetworkDevice {
  id: string;
  name: string;
  host: string;
  type: DeviceType;
  groupId: string;
  parentId: string | null;
  protocol: ProtocolType;
  port: number;
  /** Solo etiqueta de referencia; nunca se guardan contraseñas en localStorage ni JSON. */
  username: string;
  credentialMode: CredentialMode;
  credentialProfileId: string | null;
  internetTarget: string;
  supportsInternetPing: boolean;
  warnLocalMs: number;
  warnInternetMs: number;
  model: string;
  firmware: string;
  notes: string;
  status: DeviceStatus;
  faultMode: FaultMode;
  paused: boolean;
  metrics: DeviceMetrics;
  history: LatencySample[];
}

export interface DeviceGroup {
  id: string;
  name: string;
  order: number;
}

export interface NetworkEvent {
  id: string;
  deviceId: string | null;
  deviceName: string;
  severity: EventSeverity;
  title: string;
  detail: string;
  localMs: number | null;
  internetMs: number | null;
  ts: number;
  read: boolean;
}

export interface AppSettings {
  theme: ThemeMode;
  accentPreset: AccentPresetId;
  windowMaterial: WindowMaterial;
  surfaceTintPct: number;
  overlayOpacityPct: number;
  sidebarMode: SidebarMode;
  dashboardViewMode: DashboardViewMode;
  cardColumns: CardColumnsOption;
  cardSize: CardSizeOption;
  textSize: TextSizeOption;
  highContrast: boolean;
  pollIntervalSec: number;
  defaultInternetTarget: string;
  globalWarnLocalMs: number;
  globalWarnInternetMs: number;
  monitoringActive: boolean;
}

export interface AppState {
  schemaVersion: number;
  devices: NetworkDevice[];
  groups: DeviceGroup[];
  credentialProfiles: CredentialProfile[];
  events: NetworkEvent[];
  settings: AppSettings;
}

export interface DashboardSummary {
  total: number;
  online: number;
  degraded: number;
  offline: number;
  paused: number;
  avgLocalMs: number | null;
  avgInternetMs: number | null;
  unreadEvents: number;
}

export interface DeviceFilter {
  search: string;
  groupId: string;
  status: string;
  type: string;
}

export interface DeviceFormInput {
  name: string;
  host: string;
  type: DeviceType;
  groupId: string;
  parentId: string | null;
  protocol: ProtocolType;
  port: number;
  username: string;
  credentialMode: CredentialMode;
  credentialProfileId: string | null;
  /** Campo opcional solo en memoria de sesión (no se guarda en disco ni JSON). */
  sessionPassword?: string;
  internetTarget: string;
  supportsInternetPing: boolean;
  warnLocalMs: number;
  warnInternetMs: number;
  model: string;
  notes: string;
}

export interface EffectiveCredential {
  mode: CredentialMode;
  profileName: string | null;
  username: string;
  hasPasswordInSession: boolean;
}

export interface ActionResult<T> {
  ok: boolean;
  data?: T;
  error?: string;
}

export interface ExportPayload {
  app: string;
  schemaVersion: number;
  exportedAt: string;
  devices: NetworkDevice[];
  groups: DeviceGroup[];
  credentialProfiles: CredentialProfile[];
  events: NetworkEvent[];
  settings: AppSettings;
}

export type TerminalLineKind = 'command' | 'output' | 'success' | 'error' | 'info';

export interface TerminalLine {
  id: string;
  kind: TerminalLineKind;
  text: string;
  ts: number;
}

export interface TopologyNodeLayout {
  device: NetworkDevice;
  x: number;
  y: number;
  level: number;
}

export interface TopologyEdgeLayout {
  fromId: string;
  toId: string;
  x1: number;
  y1: number;
  x2: number;
  y2: number;
  status: DeviceStatus;
  latencyLabel: string;
}

export interface TopologyLayout {
  width: number;
  height: number;
  nodes: TopologyNodeLayout[];
  edges: TopologyEdgeLayout[];
}

export interface ToastMessage {
  id: string;
  severity: EventSeverity;
  title: string;
  detail?: string;
}

export interface AccentPresetOption {
  id: AccentPresetId;
  label: string;
  lightHex: string;
  darkHex: string;
  lightSoft: string;
  darkSoft: string;
}
