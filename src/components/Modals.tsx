import { FormEvent, useState } from 'react';
import { Eye, EyeOff, Pencil, Plus, Trash2, X } from 'lucide-react';
import {
  CredentialMode,
  CredentialProfile,
  DeviceFormInput,
  DeviceGroup,
  DeviceType,
  NetworkDevice,
  ProtocolType,
} from '../types/app';
import {
  DEFAULT_PORTS,
  DEVICE_TYPE_LABELS,
  hasDeviceSessionSecret,
  hasProfileSessionSecret,
  INTERNET_TARGET_OPTIONS,
  PROTOCOL_LABELS,
} from '../services/backend';

interface DeviceFormModalProps {
  mode: 'create' | 'edit';
  initialDevice?: NetworkDevice;
  groups: DeviceGroup[];
  credentialProfiles: CredentialProfile[];
  allDevices: NetworkDevice[];
  defaultInternetTarget: string;
  defaultWarnLocalMs: number;
  defaultWarnInternetMs: number;
  onClose: () => void;
  onSubmit: (input: DeviceFormInput) => string | null;
}

export function DeviceFormModal({
  mode,
  initialDevice,
  groups,
  credentialProfiles,
  allDevices,
  defaultInternetTarget,
  defaultWarnLocalMs,
  defaultWarnInternetMs,
  onClose,
  onSubmit,
}: DeviceFormModalProps) {
  const [form, setForm] = useState<DeviceFormInput>(() =>
    initialDevice
      ? {
          name: initialDevice.name,
          host: initialDevice.host,
          type: initialDevice.type,
          groupId: initialDevice.groupId,
          parentId: initialDevice.parentId,
          protocol: initialDevice.protocol,
          port: initialDevice.port,
          username: initialDevice.username,
          credentialMode: initialDevice.credentialMode,
          credentialProfileId: initialDevice.credentialProfileId,
          sessionPassword: '',
          internetTarget: initialDevice.internetTarget,
          supportsInternetPing: initialDevice.supportsInternetPing,
          warnLocalMs: initialDevice.warnLocalMs,
          warnInternetMs: initialDevice.warnInternetMs,
          model: initialDevice.model,
          notes: initialDevice.notes,
        }
      : {
          name: '',
          host: '',
          type: 'mikrotik',
          groupId: groups[0]?.id ?? 'grp-core',
          parentId: allDevices.find((d) => d.type === 'mikrotik')?.id ?? allDevices[0]?.id ?? null,
          protocol: 'ssh',
          port: 22,
          username: '',
          credentialMode: credentialProfiles[0] ? 'shared' : 'custom',
          credentialProfileId: credentialProfiles[0]?.id ?? null,
          sessionPassword: '',
          internetTarget: defaultInternetTarget,
          supportsInternetPing: true,
          warnLocalMs: defaultWarnLocalMs,
          warnInternetMs: defaultWarnInternetMs,
          model: '',
          notes: '',
        },
  );
  const [showPass, setShowPass] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const handleTypeChange = (type: DeviceType) => {
    const nextProtocol: ProtocolType =
      type === 'mikrotik'
        ? 'ssh'
        : type === 'ubnt'
          ? 'api_ubnt'
          : type === 'switch'
            ? 'api_mikrotik'
            : type === 'ap_wifi'
              ? 'ssh'
              : 'icmp';
    setForm((prev) => ({
      ...prev,
      type,
      protocol: nextProtocol,
      port: DEFAULT_PORTS[nextProtocol],
      credentialMode:
        nextProtocol === 'icmp'
          ? 'none'
          : prev.credentialMode === 'none'
            ? credentialProfiles[0]
              ? 'shared'
              : 'custom'
            : prev.credentialMode,
      supportsInternetPing:
        type === 'mikrotik' || type === 'ubnt' || type === 'switch' || type === 'ap_wifi',
    }));
  };

  const handleProtocolChange = (protocol: ProtocolType) => {
    setForm((prev) => ({
      ...prev,
      protocol,
      port: DEFAULT_PORTS[protocol],
      credentialMode:
        protocol === 'icmp'
          ? 'none'
          : prev.credentialMode === 'none'
            ? credentialProfiles[0]
              ? 'shared'
              : 'custom'
            : prev.credentialMode,
    }));
  };

  const handleSubmit = (e: FormEvent) => {
    e.preventDefault();
    const err = onSubmit(form);
    if (err) {
      setError(err);
      return;
    }
    onClose();
  };

  const parentCandidates = allDevices.filter((d) => d.id !== initialDevice?.id);
  const selectedProfile = credentialProfiles.find((p) => p.id === form.credentialProfileId);
  const deviceHasCustomSecret = initialDevice ? hasDeviceSessionSecret(initialDevice.id) : false;

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center p-4"
      style={{ backgroundColor: 'rgba(0, 0, 0, 0.45)' }}
      role="dialog"
      aria-modal="true"
      aria-labelledby="device-modal-title"
    >
      <div className="fluent-overlay rounded-[8px] w-full max-w-lg max-h-[90vh] flex flex-col shadow-2xl animate-np-in">
        <div className="px-5 py-4 border-b border-[var(--np-border)] flex items-center justify-between">
          <h2 id="device-modal-title" className="text-sm font-semibold text-[var(--np-text)]">
            {mode === 'create' ? 'Añadir equipo a la red' : 'Editar equipo'}
          </h2>
          <button
            type="button"
            onClick={onClose}
            aria-label="Cerrar diálogo"
            className="fluent-control fluent-focus w-8 h-8 inline-flex items-center justify-center"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        <form onSubmit={handleSubmit} className="overflow-y-auto px-5 py-4 space-y-3.5 text-xs">
          {error && (
            <div
              className="px-3 py-2 rounded-[6px] border text-xs"
              style={{
                backgroundColor: 'var(--np-err-soft)',
                borderColor: 'var(--np-err)',
                color: 'var(--np-err)',
              }}
            >
              {error}
            </div>
          )}

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
            <div className="sm:col-span-2">
              <label htmlFor="dev-name" className="block font-medium text-[var(--np-text)] mb-1">
                Nombre del equipo *
              </label>
              <input
                id="dev-name"
                type="text"
                value={form.name}
                onChange={(e) => setForm((p) => ({ ...p, name: e.target.value }))}
                placeholder="Ej. MikroTik Nodo Norte"
                className="fluent-control fluent-focus w-full h-9 px-3"
              />
            </div>

            <div>
              <label htmlFor="dev-host" className="block font-medium text-[var(--np-text)] mb-1">
                Dirección IP o host *
              </label>
              <input
                id="dev-host"
                type="text"
                value={form.host}
                onChange={(e) => setForm((p) => ({ ...p, host: e.target.value }))}
                placeholder="192.168.88.1"
                className="fluent-control fluent-focus w-full h-9 px-3 font-mono"
              />
            </div>

            <div>
              <label htmlFor="dev-type" className="block font-medium text-[var(--np-text)] mb-1">
                Tipo de equipo
              </label>
              <select
                id="dev-type"
                value={form.type}
                onChange={(e) => handleTypeChange(e.target.value as DeviceType)}
                className="fluent-control fluent-focus w-full h-9 px-2.5"
              >
                {(Object.keys(DEVICE_TYPE_LABELS) as DeviceType[]).map((t) => (
                  <option key={t} value={t}>
                    {DEVICE_TYPE_LABELS[t]}
                  </option>
                ))}
              </select>
            </div>

            <div>
              <label htmlFor="dev-group" className="block font-medium text-[var(--np-text)] mb-1">
                Grupo
              </label>
              <select
                id="dev-group"
                value={form.groupId}
                onChange={(e) => setForm((p) => ({ ...p, groupId: e.target.value }))}
                className="fluent-control fluent-focus w-full h-9 px-2.5"
              >
                {groups.map((g) => (
                  <option key={g.id} value={g.id}>
                    {g.name}
                  </option>
                ))}
              </select>
            </div>

            <div>
              <label htmlFor="dev-parent" className="block font-medium text-[var(--np-text)] mb-1">
                Conectado a (topología)
              </label>
              <select
                id="dev-parent"
                value={form.parentId ?? ''}
                onChange={(e) =>
                  setForm((p) => ({ ...p, parentId: e.target.value ? e.target.value : null }))
                }
                className="fluent-control fluent-focus w-full h-9 px-2.5"
              >
                <option value="">Ninguno (nodo raíz)</option>
                {parentCandidates.map((d) => (
                  <option key={d.id} value={d.id}>
                    {d.name}
                  </option>
                ))}
              </select>
            </div>

            <div>
              <label
                htmlFor="dev-protocol"
                className="block font-medium text-[var(--np-text)] mb-1"
              >
                Método de conexión
              </label>
              <select
                id="dev-protocol"
                value={form.protocol}
                onChange={(e) => handleProtocolChange(e.target.value as ProtocolType)}
                className="fluent-control fluent-focus w-full h-9 px-2.5"
              >
                {(Object.keys(PROTOCOL_LABELS) as ProtocolType[]).map((pr) => (
                  <option key={pr} value={pr}>
                    {PROTOCOL_LABELS[pr]}
                  </option>
                ))}
              </select>
            </div>

            <div>
              <label htmlFor="dev-port" className="block font-medium text-[var(--np-text)] mb-1">
                Puerto
              </label>
              <input
                id="dev-port"
                type="number"
                min={0}
                max={65535}
                disabled={form.protocol === 'icmp'}
                value={form.port}
                onChange={(e) => setForm((p) => ({ ...p, port: Number(e.target.value) || 0 }))}
                className="fluent-control fluent-focus w-full h-9 px-3 font-mono tabular-nums disabled:opacity-50"
              />
            </div>

            <div className="sm:col-span-2">
              <label htmlFor="dev-model" className="block font-medium text-[var(--np-text)] mb-1">
                Modelo (opcional)
              </label>
              <input
                id="dev-model"
                type="text"
                value={form.model}
                onChange={(e) => setForm((p) => ({ ...p, model: e.target.value }))}
                placeholder="Ej. hEX S / LiteBeam 5AC"
                className="fluent-control fluent-focus w-full h-9 px-3"
              />
            </div>
          </div>

          {/* Credenciales SSH / API (compartidas o propias) */}
          <div className="pt-3 border-t border-[var(--np-border)] space-y-2.5">
            <span className="block font-medium text-[var(--np-text)]">
              Credenciales SSH / API
            </span>
            <div className="grid grid-cols-3 gap-1.5">
              {(
                [
                  { id: 'none', label: 'Sin acceso' },
                  { id: 'shared', label: 'Perfil compartido' },
                  { id: 'custom', label: 'Propias' },
                ] as { id: CredentialMode; label: string }[]
              ).map((opt) => {
                const active = form.credentialMode === opt.id;
                return (
                  <button
                    key={opt.id}
                    type="button"
                    onClick={() =>
                      setForm((p) => ({
                        ...p,
                        credentialMode: opt.id,
                        credentialProfileId:
                          opt.id === 'shared'
                            ? p.credentialProfileId ?? credentialProfiles[0]?.id ?? null
                            : null,
                      }))
                    }
                    className="fluent-focus h-8 px-2 rounded-[6px] border text-[11px] font-medium transition-colors"
                    style={{
                      backgroundColor: active ? 'var(--np-accent-soft)' : 'transparent',
                      borderColor: active ? 'var(--np-accent)' : 'var(--np-border)',
                      color: active ? 'var(--np-accent)' : 'var(--np-text-muted)',
                    }}
                  >
                    {opt.label}
                  </button>
                );
              })}
            </div>

            {form.credentialMode === 'shared' && (
              <div className="space-y-1.5">
                {credentialProfiles.length === 0 ? (
                  <p className="text-[11px] text-[var(--np-text-subtle)]">
                    No hay perfiles compartidos creados todavía. Puedes crearlos en Ajustes → Perfiles de credenciales o elegir "Propias".
                  </p>
                ) : (
                  <>
                    <select
                      value={form.credentialProfileId ?? ''}
                      onChange={(e) =>
                        setForm((p) => ({
                          ...p,
                          credentialProfileId: e.target.value || null,
                        }))
                      }
                      aria-label="Seleccionar perfil compartido"
                      className="fluent-control fluent-focus w-full h-9 px-2.5"
                    >
                      {credentialProfiles.map((pr) => (
                        <option key={pr.id} value={pr.id}>
                          {pr.name} ({pr.username})
                        </option>
                      ))}
                    </select>
                    {selectedProfile && (
                      <p className="text-[11px] text-[var(--np-text-subtle)]">
                        Usuario: <span className="font-mono">{selectedProfile.username}</span> ·{' '}
                        {hasProfileSessionSecret(selectedProfile.id)
                          ? 'Contraseña cargada en esta sesión'
                          : 'Sin contraseña en esta sesión'}
                      </p>
                    )}
                  </>
                )}
              </div>
            )}

            {form.credentialMode === 'custom' && (
              <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
                <div>
                  <label htmlFor="dev-user" className="block text-[var(--np-text-muted)] mb-1">
                    Usuario *
                  </label>
                  <input
                    id="dev-user"
                    type="text"
                    value={form.username}
                    onChange={(e) => setForm((p) => ({ ...p, username: e.target.value }))}
                    placeholder="admin"
                    className="fluent-control fluent-focus w-full h-9 px-3 font-mono"
                  />
                </div>
                <div>
                  <label htmlFor="dev-pass" className="block text-[var(--np-text-muted)] mb-1">
                    Contraseña (solo sesión)
                  </label>
                  <div className="relative">
                    <input
                      id="dev-pass"
                      type={showPass ? 'text' : 'password'}
                      value={form.sessionPassword ?? ''}
                      onChange={(e) =>
                        setForm((p) => ({ ...p, sessionPassword: e.target.value }))
                      }
                      placeholder={deviceHasCustomSecret ? 'Clave activa en sesión' : 'Opcional'}
                      autoComplete="new-password"
                      className="fluent-control fluent-focus w-full h-9 pl-3 pr-9 font-mono"
                    />
                    <button
                      type="button"
                      onClick={() => setShowPass((v) => !v)}
                      aria-label={showPass ? 'Ocultar contraseña' : 'Mostrar contraseña'}
                      className="absolute right-2 top-1/2 -translate-y-1/2 p-1 text-[var(--np-text-subtle)] hover:text-[var(--np-text)]"
                    >
                      {showPass ? (
                        <EyeOff className="w-3.5 h-3.5" />
                      ) : (
                        <Eye className="w-3.5 h-3.5" />
                      )}
                    </button>
                  </div>
                </div>
                <p className="sm:col-span-2 text-[11px] text-[var(--np-text-subtle)]">
                  Por seguridad, la contraseña solo se mantiene en memoria durante esta sesión y nunca se guarda en localStorage ni JSON.
                </p>
              </div>
            )}
          </div>

          <div className="pt-2 border-t border-[var(--np-border)] space-y-3">
            <label className="inline-flex items-center gap-2 cursor-pointer text-[var(--np-text)] font-medium">
              <input
                type="checkbox"
                checked={form.supportsInternetPing}
                onChange={(e) =>
                  setForm((p) => ({ ...p, supportsInternetPing: e.target.checked }))
                }
                className="rounded border-[var(--np-border-strong)]"
              />
              Medir ping remoto hacia internet desde este equipo (SSH / API)
            </label>

            <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
              <div>
                <label htmlFor="dev-wan" className="block font-medium text-[var(--np-text)] mb-1">
                  Destino WAN
                </label>
                <input
                  id="dev-wan"
                  type="text"
                  list="wan-targets"
                  disabled={!form.supportsInternetPing}
                  value={form.internetTarget}
                  onChange={(e) => setForm((p) => ({ ...p, internetTarget: e.target.value }))}
                  className="fluent-control fluent-focus w-full h-9 px-3 font-mono disabled:opacity-50"
                />
                <datalist id="wan-targets">
                  {INTERNET_TARGET_OPTIONS.map((ip) => (
                    <option key={ip} value={ip} />
                  ))}
                </datalist>
              </div>

              <div>
                <label
                  htmlFor="dev-warn-local"
                  className="block font-medium text-[var(--np-text)] mb-1"
                >
                  Alerta local (ms)
                </label>
                <input
                  id="dev-warn-local"
                  type="number"
                  min={1}
                  max={2000}
                  value={form.warnLocalMs}
                  onChange={(e) =>
                    setForm((p) => ({ ...p, warnLocalMs: Number(e.target.value) || 20 }))
                  }
                  className="fluent-control fluent-focus w-full h-9 px-3 font-mono tabular-nums"
                />
              </div>

              <div>
                <label
                  htmlFor="dev-warn-wan"
                  className="block font-medium text-[var(--np-text)] mb-1"
                >
                  Alerta WAN (ms)
                </label>
                <input
                  id="dev-warn-wan"
                  type="number"
                  min={1}
                  max={3000}
                  value={form.warnInternetMs}
                  onChange={(e) =>
                    setForm((p) => ({ ...p, warnInternetMs: Number(e.target.value) || 95 }))
                  }
                  className="fluent-control fluent-focus w-full h-9 px-3 font-mono tabular-nums"
                />
              </div>
            </div>

            <div>
              <label htmlFor="dev-notes" className="block font-medium text-[var(--np-text)] mb-1">
                Notas (opcional)
              </label>
              <textarea
                id="dev-notes"
                rows={2}
                value={form.notes}
                onChange={(e) => setForm((p) => ({ ...p, notes: e.target.value }))}
                placeholder="Ubicación física, antena, puerto PoE..."
                className="fluent-control fluent-focus w-full px-3 py-2 resize-none"
              />
            </div>
          </div>

          <div className="pt-3 border-t border-[var(--np-border)] flex items-center justify-end gap-2">
            <button
              type="button"
              onClick={onClose}
              className="fluent-control fluent-focus h-9 px-4 font-medium"
            >
              Cancelar
            </button>
            <button
              type="submit"
              className="fluent-focus h-9 px-4 rounded-[6px] font-medium"
              style={{ backgroundColor: 'var(--np-accent)', color: 'var(--np-accent-contrast)' }}
            >
              {mode === 'create' ? 'Añadir equipo' : 'Guardar cambios'}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}

interface GroupsModalProps {
  groups: DeviceGroup[];
  deviceCountByGroup: Record<string, number>;
  onClose: () => void;
  onAddGroup: (name: string) => string | null;
  onRenameGroup: (groupId: string, name: string) => string | null;
  onDeleteGroup: (groupId: string) => string | null;
}

export function GroupsModal({
  groups,
  deviceCountByGroup,
  onClose,
  onAddGroup,
  onRenameGroup,
  onDeleteGroup,
}: GroupsModalProps) {
  const [newName, setNewName] = useState('');
  const [editingId, setEditingId] = useState<string | null>(null);
  const [editingName, setEditingName] = useState('');
  const [error, setError] = useState<string | null>(null);

  const handleAdd = (e: FormEvent) => {
    e.preventDefault();
    const err = onAddGroup(newName);
    if (err) {
      setError(err);
      return;
    }
    setError(null);
    setNewName('');
  };

  const handleSaveRename = (groupId: string) => {
    const err = onRenameGroup(groupId, editingName);
    if (err) {
      setError(err);
      return;
    }
    setError(null);
    setEditingId(null);
  };

  const handleDelete = (groupId: string) => {
    const err = onDeleteGroup(groupId);
    if (err) {
      setError(err);
      return;
    }
    setError(null);
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center p-4"
      style={{ backgroundColor: 'rgba(0, 0, 0, 0.45)' }}
      role="dialog"
      aria-modal="true"
      aria-labelledby="groups-modal-title"
    >
      <div className="fluent-overlay rounded-[8px] w-full max-w-md shadow-2xl animate-np-in">
        <div className="px-5 py-4 border-b border-[var(--np-border)] flex items-center justify-between">
          <h2 id="groups-modal-title" className="text-sm font-semibold text-[var(--np-text)]">
            Administrar grupos
          </h2>
          <button
            type="button"
            onClick={onClose}
            aria-label="Cerrar grupos"
            className="fluent-control fluent-focus w-8 h-8 inline-flex items-center justify-center"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="p-5 space-y-4">
          {error && (
            <div
              className="px-3 py-2 rounded-[6px] border text-xs"
              style={{
                backgroundColor: 'var(--np-err-soft)',
                borderColor: 'var(--np-err)',
                color: 'var(--np-err)',
              }}
            >
              {error}
            </div>
          )}

          <form onSubmit={handleAdd} className="flex items-center gap-2">
            <input
              type="text"
              value={newName}
              onChange={(e) => setNewName(e.target.value)}
              placeholder="Nuevo grupo (ej. Sector Este)"
              className="fluent-control fluent-focus flex-1 h-9 px-3 text-xs"
            />
            <button
              type="submit"
              className="fluent-focus h-9 px-3 rounded-[6px] text-xs font-medium inline-flex items-center gap-1 shrink-0"
              style={{ backgroundColor: 'var(--np-accent)', color: 'var(--np-accent-contrast)' }}
            >
              <Plus className="w-3.5 h-3.5" aria-hidden="true" />
              Crear
            </button>
          </form>

          <ul className="divide-y divide-[var(--np-border)] border border-[var(--np-border)] rounded-[6px]">
            {groups.map((group) => {
              const count = deviceCountByGroup[group.id] ?? 0;
              const isEditing = editingId === group.id;
              return (
                <li
                  key={group.id}
                  className="px-3 py-2.5 flex items-center justify-between gap-2 text-xs"
                >
                  {isEditing ? (
                    <div className="flex-1 flex items-center gap-2">
                      <input
                        type="text"
                        value={editingName}
                        onChange={(e) => setEditingName(e.target.value)}
                        className="fluent-control fluent-focus flex-1 h-8 px-2 text-xs"
                      />
                      <button
                        type="button"
                        onClick={() => handleSaveRename(group.id)}
                        className="text-xs font-medium text-[var(--np-accent)] hover:underline"
                      >
                        Guardar
                      </button>
                      <button
                        type="button"
                        onClick={() => setEditingId(null)}
                        className="text-xs text-[var(--np-text-subtle)] hover:underline"
                      >
                        Cancelar
                      </button>
                    </div>
                  ) : (
                    <>
                      <div className="min-w-0">
                        <p className="font-medium text-[var(--np-text)] truncate">{group.name}</p>
                        <p className="text-[11px] text-[var(--np-text-subtle)] tabular-nums">
                          {count} {count === 1 ? 'equipo' : 'equipos'}
                        </p>
                      </div>
                      <div className="flex items-center gap-1 shrink-0">
                        <button
                          type="button"
                          onClick={() => {
                            setEditingId(group.id);
                            setEditingName(group.name);
                          }}
                          aria-label={`Renombrar ${group.name}`}
                          className="fluent-control fluent-focus w-7 h-7 inline-flex items-center justify-center"
                        >
                          <Pencil className="w-3.5 h-3.5" />
                        </button>
                        <button
                          type="button"
                          onClick={() => handleDelete(group.id)}
                          aria-label={`Eliminar ${group.name}`}
                          className="fluent-control fluent-focus w-7 h-7 inline-flex items-center justify-center"
                          style={{ color: 'var(--np-err)' }}
                        >
                          <Trash2 className="w-3.5 h-3.5" />
                        </button>
                      </div>
                    </>
                  )}
                </li>
              );
            })}
          </ul>
        </div>
      </div>
    </div>
  );
}
