import { FormEvent, useEffect, useRef, useState } from 'react';
import { Play, Trash2 } from 'lucide-react';
import { CredentialProfile, NetworkDevice, TerminalLine } from '../types/app';
import {
  DEVICE_TYPE_LABELS,
  executeTerminalCommand,
  formatMs,
  getEffectiveCredential,
  getQuickCommands,
  getTerminalPrompt,
  PROTOCOL_LABELS,
} from '../services/backend';
import { StatusTextIndicator } from './FluentBits';

interface TerminalViewProps {
  devices: NetworkDevice[];
  credentialProfiles: CredentialProfile[];
  activeDeviceId: string | null;
  onChangeDevice: (deviceId: string) => void;
}

export function TerminalView({
  devices,
  credentialProfiles,
  activeDeviceId,
  onChangeDevice,
}: TerminalViewProps) {
  const activeDevice =
    devices.find((d) => d.id === activeDeviceId) ??
    devices.find((d) => d.type === 'mikrotik') ??
    devices[0] ??
    null;

  const [linesByDevice, setLinesByDevice] = useState<Record<string, TerminalLine[]>>({});
  const [command, setCommand] = useState('');
  const endRef = useRef<HTMLDivElement | null>(null);

  const effectiveCred = activeDevice
    ? getEffectiveCredential(activeDevice, credentialProfiles)
    : null;

  const lines = activeDevice
    ? (linesByDevice[activeDevice.id] ?? [
        {
          id: 'banner-1',
          kind: 'info' as const,
          text: `Sesión SSH simulada conectada a ${activeDevice.name} (${activeDevice.host}:${activeDevice.port || 22}) · ${activeDevice.firmware}`,
          ts: Date.now(),
        },
        {
          id: 'banner-2',
          kind: 'info' as const,
          text: 'Usa los botones de diagnóstico rápido o escribe "help" para ver comandos soportados.',
          ts: Date.now(),
        },
      ])
    : [];

  useEffect(() => {
    endRef.current?.scrollIntoView({ behavior: 'smooth', block: 'end' });
  }, [lines.length, activeDevice?.id]);

  if (!activeDevice) {
    return (
      <div className="fluent-panel px-6 py-16 text-center animate-np-in">
        <p className="text-sm font-medium text-[var(--np-text)]">
          No hay equipos disponibles para abrir sesión SSH
        </p>
      </div>
    );
  }

  const runCmd = (raw: string) => {
    if (!raw.trim()) return;
    if (raw.trim() === 'clear' || raw.trim() === 'cls') {
      setLinesByDevice((prev) => ({ ...prev, [activeDevice.id]: [] }));
      setCommand('');
      return;
    }
    const output = executeTerminalCommand(
      activeDevice,
      raw,
      effectiveCred?.username || undefined,
    );
    setLinesByDevice((prev) => {
      const current = prev[activeDevice.id] ?? lines;
      return {
        ...prev,
        [activeDevice.id]: [...current, ...output].slice(-120),
      };
    });
    setCommand('');
  };

  const handleSubmit = (e: FormEvent) => {
    e.preventDefault();
    runCmd(command);
  };

  const quickCommands = getQuickCommands(activeDevice);
  const prompt = getTerminalPrompt(activeDevice, effectiveCred?.username || undefined);

  return (
    <div className="space-y-4 animate-np-in">
      <div className="flex flex-col lg:flex-row lg:items-center justify-between gap-3">
        <div className="flex flex-wrap items-center gap-3">
          <select
            value={activeDevice.id}
            onChange={(e) => onChangeDevice(e.target.value)}
            aria-label="Seleccionar equipo para SSH"
            className="fluent-control fluent-focus h-9 px-3 text-xs font-medium min-w-[240px]"
          >
            {devices.map((d) => (
              <option key={d.id} value={d.id}>
                {d.name} ({d.host})
              </option>
            ))}
          </select>
          <StatusTextIndicator status={activeDevice.status} compact />
          <span className="text-xs text-[var(--np-text-subtle)]">
            {DEVICE_TYPE_LABELS[activeDevice.type]} · {PROTOCOL_LABELS[activeDevice.protocol]}
            {effectiveCred?.profileName ? ` · Perfil: ${effectiveCred.profileName}` : ''}
            {activeDevice.supportsInternetPing
              ? ` · Local ${formatMs(activeDevice.metrics.localMs)} / WAN ${formatMs(activeDevice.metrics.internetMs)}`
              : ''}
          </span>
        </div>

        <button
          type="button"
          onClick={() => setLinesByDevice((prev) => ({ ...prev, [activeDevice.id]: [] }))}
          className="fluent-control fluent-focus h-9 px-3 text-xs font-medium inline-flex items-center gap-1.5 self-start lg:self-auto"
        >
          <Trash2 className="w-3.5 h-3.5" aria-hidden="true" />
          Limpiar consola
        </button>
      </div>

      {/* Botones de diagnóstico rápido */}
      <div className="flex flex-wrap items-center gap-2">
        <span className="text-xs text-[var(--np-text-muted)] mr-1">Pruebas rápidas:</span>
        {quickCommands.map((qc) => (
          <button
            key={qc.command}
            type="button"
            onClick={() => runCmd(qc.command)}
            className="fluent-control fluent-focus h-8 px-3 text-xs inline-flex items-center gap-1.5"
          >
            <Play className="w-3 h-3 text-[var(--np-accent)]" aria-hidden="true" />
            {qc.label}
          </button>
        ))}
      </div>

      {/* Superficie de consola estilo Windows Terminal */}
      <div className="fluent-panel overflow-hidden flex flex-col">
        <div
          className="px-4 py-2.5 border-b border-[var(--np-border)] flex items-center justify-between text-xs font-mono"
          style={{ backgroundColor: '#16181c', color: '#a5adba' }}
        >
          <span>
            {activeDevice.username || 'admin'}@{activeDevice.host}:{activeDevice.port || 22}
          </span>
          <span>Simulación local · RouterOS / airOS</span>
        </div>

        <div
          className="p-4 h-[380px] overflow-y-auto font-mono text-xs leading-relaxed space-y-2"
          style={{ backgroundColor: '#0c0e12', color: '#e4e7ec' }}
        >
          {lines.length === 0 ? (
            <p style={{ color: '#7d8594' }}>
              Consola limpia. Ejecuta una prueba rápida o escribe un comando abajo.
            </p>
          ) : (
            lines.map((line) => (
              <pre
                key={line.id}
                className="whitespace-pre-wrap break-words m-0"
                style={{
                  color:
                    line.kind === 'command'
                      ? '#60cdff'
                      : line.kind === 'success'
                        ? '#6ccb5f'
                        : line.kind === 'error'
                          ? '#ff99a4'
                          : line.kind === 'info'
                            ? '#9aa3b2'
                            : '#e4e7ec',
                }}
              >
                {line.text}
              </pre>
            ))
          )}
          <div ref={endRef} />
        </div>

        <form
          onSubmit={handleSubmit}
          className="px-4 py-3 border-t flex items-center gap-2 font-mono text-xs"
          style={{ backgroundColor: '#12151a', borderColor: '#2a2e37' }}
        >
          <span className="shrink-0 select-none" style={{ color: '#60cdff' }}>
            {prompt}
          </span>
          <input
            type="text"
            value={command}
            onChange={(e) => setCommand(e.target.value)}
            placeholder="Escribe un comando (ej. /ping 1.1.1.1 count=4)"
            aria-label="Comando SSH"
            className="flex-1 bg-transparent outline-none text-xs"
            style={{ color: '#f2f4f8' }}
          />
          <button
            type="submit"
            className="h-7 px-3 rounded-[5px] text-xs font-sans font-medium shrink-0"
            style={{ backgroundColor: 'var(--np-accent)', color: 'var(--np-accent-contrast)' }}
          >
            Ejecutar
          </button>
        </form>
      </div>
    </div>
  );
}
