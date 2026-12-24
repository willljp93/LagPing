import {
  AlertTriangle,
  CheckCircle2,
  Globe,
  Info,
  Monitor,
  Network,
  PauseCircle,
  Radio,
  Router,
  Wifi,
  XCircle,
} from 'lucide-react';
import { DeviceStatus, DeviceType, EventSeverity } from '../types/app';
import { SEVERITY_LABELS, STATUS_LABELS } from '../services/backend';

export function DeviceTypeIcon({
  type,
  className = 'w-4 h-4',
}: {
  type: DeviceType;
  className?: string;
}) {
  switch (type) {
    case 'wan':
      return <Globe className={className} aria-hidden="true" />;
    case 'mikrotik':
      return <Router className={className} aria-hidden="true" />;
    case 'ubnt':
      return <Radio className={className} aria-hidden="true" />;
    case 'switch':
      return <Network className={className} aria-hidden="true" />;
    case 'ap_wifi':
      return <Wifi className={className} aria-hidden="true" />;
    case 'pc':
      return <Monitor className={className} aria-hidden="true" />;
  }
}

export function getStatusColorVar(status: DeviceStatus): string {
  switch (status) {
    case 'online':
      return 'var(--np-ok)';
    case 'degraded':
      return 'var(--np-warn)';
    case 'offline':
      return 'var(--np-err)';
    case 'paused':
      return 'var(--np-text-subtle)';
  }
}

export function StatusTextIndicator({
  status,
  compact = false,
}: {
  status: DeviceStatus;
  compact?: boolean;
}) {
  const color = getStatusColorVar(status);
  const label = STATUS_LABELS[status];
  const iconClass = compact ? 'w-3.5 h-3.5 shrink-0' : 'w-4 h-4 shrink-0';

  return (
    <span
      className="inline-flex items-center gap-1.5 text-xs font-medium whitespace-nowrap shrink-0"
      style={{ color }}
    >
      {status === 'online' && <CheckCircle2 className={iconClass} aria-hidden="true" />}
      {status === 'degraded' && <AlertTriangle className={iconClass} aria-hidden="true" />}
      {status === 'offline' && <XCircle className={iconClass} aria-hidden="true" />}
      {status === 'paused' && <PauseCircle className={iconClass} aria-hidden="true" />}
      <span>{label}</span>
    </span>
  );
}

export function SeverityTextIndicator({ severity }: { severity: EventSeverity }) {
  const color =
    severity === 'critical'
      ? 'var(--np-err)'
      : severity === 'warning'
        ? 'var(--np-warn)'
        : severity === 'recovery'
          ? 'var(--np-ok)'
          : 'var(--np-accent)';
  const iconClass = 'w-3.5 h-3.5 shrink-0';

  return (
    <span
      className="inline-flex items-center gap-1.5 text-xs font-medium whitespace-nowrap shrink-0"
      style={{ color }}
    >
      {severity === 'critical' && <XCircle className={iconClass} aria-hidden="true" />}
      {severity === 'warning' && <AlertTriangle className={iconClass} aria-hidden="true" />}
      {severity === 'recovery' && <CheckCircle2 className={iconClass} aria-hidden="true" />}
      {severity === 'info' && <Info className={iconClass} aria-hidden="true" />}
      <span>{SEVERITY_LABELS[severity]}</span>
    </span>
  );
}
