import { ChangeEvent, FormEvent, useRef, useState } from 'react';
import {
  Download,
  Eye,
  EyeOff,
  KeyRound,
  Moon,
  Pencil,
  Plus,
  RotateCcw,
  Sun,
  Trash2,
  Upload,
} from 'lucide-react';
import {
  AppSettings,
  CredentialProfile,
  SidebarMode,
  TextSizeOption,
  WindowMaterial,
} from '../types/app';
import {
  APP_BRAND_NAME,
  ACCENT_PRESETS,
  hasProfileSessionSecret,
  INTERNET_TARGET_OPTIONS,
  POLL_INTERVAL_OPTIONS,
  resolveAccentColors,
  SIDEBAR_MODE_LABELS,
  TEXT_SIZE_LABELS,
  WINDOW_MATERIAL_LABELS,
  WINDOW_MATERIAL_ORDER,
} from '../services/backend';
import { FluentTooltip } from './FluentTooltip';

interface SettingsViewProps {
  settings: AppSettings;
  deviceCount: number;
  groupCount: number;
  credentialProfiles: CredentialProfile[];
  profileUsageCount: Record<string, number>;
  onUpdateSettings: (patch: Partial<AppSettings>) => void;
  onTestAlert: () => void;
  onAddCredentialProfile: (input: {
    name: string;
    username: string;
    notes: string;
    sessionPassword?: string;
  }) => string | null;
  onUpdateCredentialProfile: (
    profileId: string,
    input: { name: string; username: string; notes: string; sessionPassword?: string },
  ) => string | null;
  onDeleteCredentialProfile: (profileId: string) => void;
  onExportJson: () => void;
  onImportJsonText: (raw: string) => void;
  onResetDemo: () => void;
}

function FluentRangeSlider({
  id,
  label,
  value,
  min,
  max,
  step = 1,
  ticks = 5,
  onChange,
  trailing,
}: {
  id: string;
  label: string;
  value: number;
  min: number;
  max: number;
  step?: number;
  ticks?: number;
  onChange: (value: number) => void;
  trailing?: React.ReactNode;
}) {
  const pct = Math.max(0, Math.min(100, ((value - min) / (max - min)) * 100));
  const tickPositions = Array.from({ length: ticks + 1 }, (_, i) => (i / ticks) * 100);

  return (
    <div className="space-y-1.5">
      <div className="flex items-center justify-between gap-3">
        <label htmlFor={id} className="text-xs font-medium text-[var(--np-text)]">
          {label}
        </label>
        <span
          className="text-xs font-mono tabular-nums font-semibold"
          style={{ color: 'var(--np-accent)' }}
        >
          {value}%
        </span>
      </div>

      <div className="flex items-center gap-3">
        <div className="flex-1 min-w-0">
          <div className="fluent-slider-wrap">
            {/* Pista base y relleno en color de acento */}
            <div
              className="absolute left-0 right-0 h-[4px] rounded-full overflow-hidden pointer-events-none"
              style={{ backgroundColor: 'var(--np-border-strong)' }}
              aria-hidden="true"
            >
              <div
                className="h-full rounded-full"
                style={{
                  width: `${pct}%`,
                  backgroundColor: 'var(--np-accent)',
                }}
              />
            </div>

            {/* Marcas de escala discretas */}
            <div
              className="absolute left-0 right-0 top-1/2 -translate-y-1/2 pointer-events-none"
              aria-hidden="true"
            >
              {tickPositions.map((pos) => (
                <span
                  key={pos}
                  className="absolute w-[1.5px] h-2.5 -translate-y-1/2 -translate-x-1/2 rounded-full"
                  style={{
                    left: `${pos}%`,
                    backgroundColor:
                      pos <= pct ? 'var(--np-accent)' : 'var(--np-border-strong)',
                    opacity: pos <= pct ? 0.6 : 0.85,
                  }}
                />
              ))}
            </div>

            <input
              id={id}
              type="range"
              min={min}
              max={max}
              step={step}
              value={value}
              onChange={(e) => onChange(Number(e.target.value))}
              className="fluent-slider"
            />
          </div>

          <div className="flex items-center justify-between text-[11px] font-mono tabular-nums text-[var(--np-text-subtle)] mt-0.5">
            <span>{min}%</span>
            <span>{max}%</span>
          </div>
        </div>

        {trailing && <div className="shrink-0 self-start -mt-1">{trailing}</div>}
      </div>
    </div>
  );
}

export function SettingsView({
  settings,
  deviceCount,
  groupCount,
  credentialProfiles,
  profileUsageCount,
  onUpdateSettings,
  onTestAlert,
  onAddCredentialProfile,
  onUpdateCredentialProfile,
  onDeleteCredentialProfile,
  onExportJson,
  onImportJsonText,
  onResetDemo,
}: SettingsViewProps) {
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const accentInfo = resolveAccentColors(settings.accentPreset, settings.theme);

  // Estado del formulario de perfiles de credenciales
  const [editingProfileId, setEditingProfileId] = useState<string | null>(null);
  const [credName, setCredName] = useState('');
  const [credUser, setCredUser] = useState('');
  const [credPass, setCredPass] = useState('');
  const [credNotes, setCredNotes] = useState('');
  const [showPass, setShowPass] = useState(false);
  const [credError, setCredError] = useState<string | null>(null);

  const handleFileChange = (e: ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    const reader = new FileReader();
    reader.onload = () => {
      if (typeof reader.result === 'string') {
        onImportJsonText(reader.result);
      }
    };
    reader.readAsText(file);
    e.target.value = '';
  };

  const resetCredForm = () => {
    setEditingProfileId(null);
    setCredName('');
    setCredUser('');
    setCredPass('');
    setCredNotes('');
    setShowPass(false);
    setCredError(null);
  };

  const handleStartEditProfile = (profile: CredentialProfile) => {
    setEditingProfileId(profile.id);
    setCredName(profile.name);
    setCredUser(profile.username);
    setCredPass('');
    setCredNotes(profile.notes);
    setShowPass(false);
    setCredError(null);
  };

  const handleSubmitProfile = (e: FormEvent) => {
    e.preventDefault();
    const err = editingProfileId
      ? onUpdateCredentialProfile(editingProfileId, {
          name: credName,
          username: credUser,
          notes: credNotes,
          sessionPassword: credPass,
        })
      : onAddCredentialProfile({
          name: credName,
          username: credUser,
          notes: credNotes,
          sessionPassword: credPass,
        });
    if (err) {
      setCredError(err);
      return;
    }
    resetCredForm();
  };

  return (
    <div className="space-y-5 max-w-4xl animate-np-in">
      {/* Apariencia Fluent (tema, acentos, materiales translúcidos y deslizadores) */}
      <section className="fluent-panel p-5 space-y-5">
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div>
            <h2 className="text-sm font-semibold text-[var(--np-text)]">
              Apariencia y materiales Fluent
            </h2>
            <p className="text-xs text-[var(--np-text-muted)] mt-0.5">
              Personaliza tema, color de acento de Windows, transparencia de {APP_BRAND_NAME} y capas flotantes.
            </p>
          </div>
        </div>

        {/* Tema + Sidebar */}
        <div className="grid grid-cols-1 sm:grid-cols-2 gap-4 pt-3 border-t border-[var(--np-border)]">
          <div>
            <label className="block text-xs font-medium text-[var(--np-text)] mb-1.5">
              Tema de la interfaz
            </label>
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={() => onUpdateSettings({ theme: 'light' })}
                className="fluent-focus h-9 px-3.5 rounded-[6px] border text-xs font-medium inline-flex items-center gap-1.5 flex-1 justify-center transition-colors"
                style={{
                  backgroundColor:
                    settings.theme === 'light' ? 'var(--np-accent-soft)' : 'transparent',
                  borderColor:
                    settings.theme === 'light' ? 'var(--np-accent)' : 'var(--np-border)',
                  color:
                    settings.theme === 'light' ? 'var(--np-accent)' : 'var(--np-text-muted)',
                }}
              >
                <Sun className="w-3.5 h-3.5" aria-hidden="true" />
                Claro
              </button>
              <button
                type="button"
                onClick={() => onUpdateSettings({ theme: 'dark' })}
                className="fluent-focus h-9 px-3.5 rounded-[6px] border text-xs font-medium inline-flex items-center gap-1.5 flex-1 justify-center transition-colors"
                style={{
                  backgroundColor:
                    settings.theme === 'dark' ? 'var(--np-accent-soft)' : 'transparent',
                  borderColor:
                    settings.theme === 'dark' ? 'var(--np-accent)' : 'var(--np-border)',
                  color:
                    settings.theme === 'dark' ? 'var(--np-accent)' : 'var(--np-text-muted)',
                }}
              >
                <Moon className="w-3.5 h-3.5" aria-hidden="true" />
                Oscuro
              </button>
            </div>
          </div>

          <div>
            <label className="block text-xs font-medium text-[var(--np-text)] mb-1.5">
              Barra lateral izquierda
            </label>
            <div className="grid grid-cols-3 gap-1.5">
              {(['expanded', 'collapsed', 'hidden'] as SidebarMode[]).map((mode) => {
                const active = settings.sidebarMode === mode;
                return (
                  <button
                    key={mode}
                    type="button"
                    onClick={() => onUpdateSettings({ sidebarMode: mode })}
                    className="fluent-focus h-9 px-2 rounded-[6px] border text-xs font-medium whitespace-nowrap transition-colors"
                    style={{
                      backgroundColor: active ? 'var(--np-accent-soft)' : 'transparent',
                      borderColor: active ? 'var(--np-accent)' : 'var(--np-border)',
                      color: active ? 'var(--np-accent)' : 'var(--np-text-muted)',
                    }}
                  >
                    {SIDEBAR_MODE_LABELS[mode]}
                  </button>
                );
              })}
            </div>
          </div>
        </div>

        {/* Selector de acentos */}
        <div className="pt-4 border-t border-[var(--np-border)] space-y-2">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <span className="text-xs font-medium text-[var(--np-text)]">
              Color de acento
            </span>
            <span className="text-[11px] text-[var(--np-text-subtle)]">
              Activo: {accentInfo.sourceLabel}
            </span>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            {ACCENT_PRESETS.map((preset) => {
              const active = settings.accentPreset === preset.id;
              const swatchHex =
                preset.id === 'auto'
                  ? resolveAccentColors('auto', settings.theme).hex
                  : settings.theme === 'dark'
                    ? preset.darkHex
                    : preset.lightHex;
              return (
                <FluentTooltip
                  key={preset.id}
                  text={
                    preset.id === 'auto'
                      ? 'Usa el color de acento de Windows cuando el navegador lo permite.'
                      : `Aplicar acento ${preset.label}`
                  }
                  side="top"
                >
                  <button
                    type="button"
                    onClick={() => onUpdateSettings({ accentPreset: preset.id })}
                    className="fluent-focus h-9 px-3 rounded-[6px] border text-xs font-medium inline-flex items-center gap-2 transition-colors whitespace-nowrap"
                    style={{
                      backgroundColor: active ? 'var(--np-accent-soft)' : 'transparent',
                      borderColor: active ? 'var(--np-accent)' : 'var(--np-border)',
                      color: active ? 'var(--np-accent)' : 'var(--np-text)',
                    }}
                  >
                    <span
                      className="w-3.5 h-3.5 rounded-[4px] border border-black/15 shrink-0"
                      style={{ backgroundColor: swatchHex }}
                      aria-hidden="true"
                    />
                    {preset.label}
                  </button>
                </FluentTooltip>
              );
            })}
          </div>
        </div>

        {/* Material de fondo de la ventana (4 opciones inspiradas en la captura) */}
        <div className="pt-4 border-t border-[var(--np-border)] space-y-2.5">
          <span className="block text-xs font-medium text-[var(--np-text)]">
            Material de fondo de la ventana
          </span>

          <div className="grid grid-cols-2 md:grid-cols-4 gap-2">
            {WINDOW_MATERIAL_ORDER.map((mat: WindowMaterial) => {
              const active = settings.windowMaterial === mat;
              return (
                <button
                  key={mat}
                  type="button"
                  onClick={() => onUpdateSettings({ windowMaterial: mat })}
                  className="fluent-focus h-10 px-3 rounded-[6px] border text-xs font-medium transition-colors whitespace-nowrap"
                  style={{
                    backgroundColor: active ? 'var(--np-accent-soft)' : 'transparent',
                    borderColor: active ? 'var(--np-accent)' : 'var(--np-border)',
                    color: active ? 'var(--np-accent)' : 'var(--np-text)',
                  }}
                >
                  {WINDOW_MATERIAL_LABELS[mat]}
                </button>
              );
            })}
          </div>

          <p className="text-[11px] text-[var(--np-text-subtle)]">
            Estado visual: {WINDOW_MATERIAL_LABELS[settings.windowMaterial]} activo
          </p>
        </div>

        {/* Deslizadores Fluent de tinte y opacidad */}
        <div className="pt-4 border-t border-[var(--np-border)] space-y-5">
          <FluentRangeSlider
            id="surface-tint-slider"
            label="Intensidad de tinte de las superficies"
            value={settings.surfaceTintPct}
            min={10}
            max={90}
            ticks={5}
            onChange={(surfaceTintPct) => onUpdateSettings({ surfaceTintPct })}
          />

          <FluentRangeSlider
            id="overlay-opacity-slider"
            label="Opacidad de capas flotantes (pop-ups, avisos y menús)"
            value={settings.overlayOpacityPct}
            min={50}
            max={100}
            ticks={4}
            onChange={(overlayOpacityPct) => onUpdateSettings({ overlayOpacityPct })}
            trailing={
              <FluentTooltip
                text="Muestra una notificación flotante temporal para comprobar su opacidad actual."
                side="left"
              >
                <button
                  type="button"
                  onClick={onTestAlert}
                  className="fluent-control fluent-focus h-9 px-3.5 text-xs font-medium whitespace-nowrap"
                >
                  Probar alerta
                </button>
              </FluentTooltip>
            }
          />
        </div>

        {/* Accesibilidad visual: tamaño de texto y mayor contraste */}
        <div className="pt-4 border-t border-[var(--np-border)] space-y-3">
          <div className="grid grid-cols-1 sm:grid-cols-2 gap-4 items-end">
            <div>
              <span className="block text-xs font-medium text-[var(--np-text)] mb-1.5">
                Tamaño de texto
              </span>
              <div className="grid grid-cols-3 gap-1.5">
                {(['small', 'normal', 'large'] as TextSizeOption[]).map((sz) => {
                  const active = settings.textSize === sz;
                  return (
                    <button
                      key={sz}
                      type="button"
                      onClick={() => onUpdateSettings({ textSize: sz })}
                      className="fluent-focus min-h-9 px-2 py-1 rounded-[6px] border text-xs font-medium whitespace-nowrap transition-colors"
                      style={{
                        backgroundColor: active ? 'var(--np-accent-soft)' : 'transparent',
                        borderColor: active ? 'var(--np-accent)' : 'var(--np-border)',
                        color: active ? 'var(--np-accent)' : 'var(--np-text-muted)',
                      }}
                    >
                      {TEXT_SIZE_LABELS[sz]}
                    </button>
                  );
                })}
              </div>
            </div>

            <label className="fluent-control fluent-focus min-h-9 px-3 py-1.5 inline-flex items-center justify-between gap-3 cursor-pointer text-xs">
              <span className="font-medium text-[var(--np-text)]">Mayor contraste en lectura</span>
              <input
                type="checkbox"
                checked={settings.highContrast}
                onChange={(e) => onUpdateSettings({ highContrast: e.target.checked })}
                className="w-4 h-4 shrink-0 accent-[var(--np-accent)]"
              />
            </label>
          </div>

          <p className="text-xs text-[var(--np-text-subtle)] leading-snug">
            Vista previa:{' '}
            <span className="text-[var(--np-text)] font-medium">MikroTik Core CCR</span>
            <span className="mx-1.5" aria-hidden="true">
              ·
            </span>
            <span className="font-mono tabular-nums text-[var(--np-text-muted)]">
              1.2 ms local · 32 ms internet
            </span>
          </p>
        </div>

        {/* Atajos de teclado */}
        <div className="pt-3 border-t border-[var(--np-border)] flex flex-wrap items-center gap-x-4 gap-y-1.5 text-[11px] text-[var(--np-text-subtle)]">
          <span className="font-medium text-[var(--np-text-muted)]">Atajos:</span>
          <span>
            <kbd className="font-mono text-[var(--np-text)]">Ctrl+K</kbd> Buscar equipo
          </span>
          <span>
            <kbd className="font-mono text-[var(--np-text)]">Ctrl+B</kbd> Barra lateral
          </span>
          <span>
            <kbd className="font-mono text-[var(--np-text)]">Alt+R</kbd> Probar ahora
          </span>
          <span>
            <kbd className="font-mono text-[var(--np-text)]">Esc</kbd> Cerrar panel
          </span>
        </div>
      </section>

      {/* Perfiles de credenciales SSH / API compartidos */}
      <section className="fluent-panel p-5 space-y-4">
        <div className="flex flex-wrap items-start justify-between gap-2">
          <div>
            <h2 className="text-sm font-semibold text-[var(--np-text)]">
              Perfiles de credenciales SSH y API
            </h2>
            <p className="text-xs text-[var(--np-text-muted)] mt-0.5">
              Define un usuario y contraseña una sola vez y reutilízalo en varios MikroTik, UBNT o switches.
            </p>
          </div>
          <span className="text-[11px] text-[var(--np-text-subtle)] inline-flex items-center gap-1.5">
            <KeyRound className="w-3.5 h-3.5" aria-hidden="true" />
            Contraseñas solo en sesión
          </span>
        </div>

        {/* Lista de perfiles */}
        {credentialProfiles.length > 0 && (
          <ul className="divide-y divide-[var(--np-border)] border border-[var(--np-border)] rounded-[6px]">
            {credentialProfiles.map((profile) => {
              const usedBy = profileUsageCount[profile.id] ?? 0;
              const hasSecret = hasProfileSessionSecret(profile.id);
              return (
                <li
                  key={profile.id}
                  className="px-3.5 py-2.5 flex flex-wrap items-center justify-between gap-3 text-xs"
                >
                  <div className="min-w-0">
                    <p className="font-medium text-[var(--np-text)] truncate">
                      {profile.name}
                    </p>
                    <p className="text-[11px] text-[var(--np-text-subtle)] mt-0.5">
                      <span className="font-mono">{profile.username}</span>
                      <span className="mx-1.5" aria-hidden="true">
                        ·
                      </span>
                      <span>
                        {usedBy} {usedBy === 1 ? 'equipo' : 'equipos'}
                      </span>
                      <span className="mx-1.5" aria-hidden="true">
                        ·
                      </span>
                      <span style={{ color: hasSecret ? 'var(--np-ok)' : undefined }}>
                        {hasSecret ? 'Clave en sesión' : 'Sin clave en sesión'}
                      </span>
                    </p>
                  </div>

                  <div className="flex items-center gap-1.5 shrink-0">
                    <FluentTooltip text="Editar este perfil compartido" side="top">
                      <button
                        type="button"
                        onClick={() => handleStartEditProfile(profile)}
                        aria-label={`Editar perfil ${profile.name}`}
                        className="fluent-control fluent-focus w-8 h-8 inline-flex items-center justify-center"
                      >
                        <Pencil className="w-3.5 h-3.5" />
                      </button>
                    </FluentTooltip>
                    <FluentTooltip
                      text="Eliminar perfil (los equipos quedarán sin perfil asignado)"
                      side="top"
                    >
                      <button
                        type="button"
                        onClick={() => {
                          if (editingProfileId === profile.id) resetCredForm();
                          onDeleteCredentialProfile(profile.id);
                        }}
                        aria-label={`Eliminar perfil ${profile.name}`}
                        className="fluent-control fluent-focus w-8 h-8 inline-flex items-center justify-center"
                        style={{ color: 'var(--np-err)' }}
                      >
                        <Trash2 className="w-3.5 h-3.5" />
                      </button>
                    </FluentTooltip>
                  </div>
                </li>
              );
            })}
          </ul>
        )}

        {/* Formulario compacto para crear/editar perfil */}
        <form
          onSubmit={handleSubmitProfile}
          className="pt-3 border-t border-[var(--np-border)] space-y-3 text-xs"
        >
          <p className="font-medium text-[var(--np-text)]">
            {editingProfileId ? 'Editar perfil compartido' : 'Nuevo perfil compartido'}
          </p>

          {credError && (
            <div
              className="px-3 py-2 rounded-[6px] border text-xs"
              style={{
                backgroundColor: 'var(--np-err-soft)',
                borderColor: 'var(--np-err)',
                color: 'var(--np-err)',
              }}
            >
              {credError}
            </div>
          )}

          <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
            <div>
              <label htmlFor="cred-name" className="block text-[var(--np-text-muted)] mb-1">
                Nombre del perfil
              </label>
              <input
                id="cred-name"
                type="text"
                value={credName}
                onChange={(e) => setCredName(e.target.value)}
                placeholder="Ej. Admin MikroTik"
                className="fluent-control fluent-focus w-full h-9 px-3"
              />
            </div>

            <div>
              <label htmlFor="cred-user" className="block text-[var(--np-text-muted)] mb-1">
                Usuario SSH / API
              </label>
              <input
                id="cred-user"
                type="text"
                value={credUser}
                onChange={(e) => setCredUser(e.target.value)}
                placeholder="lagping_ro"
                className="fluent-control fluent-focus w-full h-9 px-3 font-mono"
              />
            </div>

            <div>
              <label htmlFor="cred-pass" className="block text-[var(--np-text-muted)] mb-1">
                Contraseña (solo sesión)
              </label>
              <div className="relative">
                <input
                  id="cred-pass"
                  type={showPass ? 'text' : 'password'}
                  value={credPass}
                  onChange={(e) => setCredPass(e.target.value)}
                  placeholder={editingProfileId ? 'Dejar vacío para conservar' : 'Opcional en demo'}
                  autoComplete="new-password"
                  className="fluent-control fluent-focus w-full h-9 pl-3 pr-9 font-mono"
                />
                <button
                  type="button"
                  onClick={() => setShowPass((v) => !v)}
                  aria-label={showPass ? 'Ocultar contraseña' : 'Mostrar contraseña'}
                  className="absolute right-2 top-1/2 -translate-y-1/2 p-1 text-[var(--np-text-subtle)] hover:text-[var(--np-text)]"
                >
                  {showPass ? <EyeOff className="w-3.5 h-3.5" /> : <Eye className="w-3.5 h-3.5" />}
                </button>
              </div>
            </div>
          </div>

          <div className="flex flex-wrap items-center justify-between gap-2">
            <p className="text-[11px] text-[var(--np-text-subtle)]">
              En este prototipo web las contraseñas no se escriben en localStorage ni en respaldos JSON.
            </p>
            <div className="flex items-center gap-2 shrink-0">
              {editingProfileId && (
                <button
                  type="button"
                  onClick={resetCredForm}
                  className="fluent-control fluent-focus h-8 px-3 font-medium"
                >
                  Cancelar
                </button>
              )}
              <button
                type="submit"
                className="fluent-focus h-8 px-3.5 rounded-[6px] font-medium inline-flex items-center gap-1.5"
                style={{
                  backgroundColor: 'var(--np-accent)',
                  color: 'var(--np-accent-contrast)',
                }}
              >
                <Plus className="w-3.5 h-3.5" aria-hidden="true" />
                {editingProfileId ? 'Guardar perfil' : 'Crear perfil'}
              </button>
            </div>
          </div>
        </form>
      </section>

      {/* Parámetros de sondeo y alertas */}
      <section className="fluent-panel p-5 space-y-4">
        <div>
          <h2 className="text-sm font-semibold text-[var(--np-text)]">
            Sondeo y umbrales globales
          </h2>
          <p className="text-xs text-[var(--np-text-muted)] mt-0.5">
            Frecuencia de comprobación y valores predeterminados para nuevos equipos.
          </p>
        </div>

        <div className="grid grid-cols-1 sm:grid-cols-3 gap-4 pt-3 border-t border-[var(--np-border)]">
          <div>
            <label
              htmlFor="poll-interval"
              className="block text-xs font-medium text-[var(--np-text)] mb-1.5"
            >
              Intervalo automático
            </label>
            <select
              id="poll-interval"
              value={settings.pollIntervalSec}
              onChange={(e) => onUpdateSettings({ pollIntervalSec: Number(e.target.value) })}
              className="fluent-control fluent-focus w-full h-9 px-3 text-xs"
            >
              {POLL_INTERVAL_OPTIONS.map((sec) => (
                <option key={sec} value={sec}>
                  Cada {sec} segundos
                </option>
              ))}
            </select>
          </div>

          <div>
            <label
              htmlFor="wan-target"
              className="block text-xs font-medium text-[var(--np-text)] mb-1.5"
            >
              Destino WAN por defecto
            </label>
            <select
              id="wan-target"
              value={settings.defaultInternetTarget}
              onChange={(e) => onUpdateSettings({ defaultInternetTarget: e.target.value })}
              className="fluent-control fluent-focus w-full h-9 px-3 text-xs font-mono"
            >
              {INTERNET_TARGET_OPTIONS.map((ip) => (
                <option key={ip} value={ip}>
                  {ip}
                </option>
              ))}
            </select>
          </div>

          <div className="grid grid-cols-2 gap-2.5">
            <div>
              <label
                htmlFor="warn-local"
                className="block text-xs font-medium text-[var(--np-text)] mb-1.5"
              >
                Local (ms)
              </label>
              <input
                id="warn-local"
                type="number"
                min={5}
                max={2000}
                value={settings.globalWarnLocalMs}
                onChange={(e) =>
                  onUpdateSettings({ globalWarnLocalMs: Math.max(5, Number(e.target.value) || 40) })
                }
                className="fluent-control fluent-focus w-full h-9 px-2.5 text-xs font-mono tabular-nums"
              />
            </div>
            <div>
              <label
                htmlFor="warn-wan"
                className="block text-xs font-medium text-[var(--np-text)] mb-1.5"
              >
                WAN (ms)
              </label>
              <input
                id="warn-wan"
                type="number"
                min={10}
                max={3000}
                value={settings.globalWarnInternetMs}
                onChange={(e) =>
                  onUpdateSettings({
                    globalWarnInternetMs: Math.max(10, Number(e.target.value) || 95),
                  })
                }
                className="fluent-control fluent-focus w-full h-9 px-2.5 text-xs font-mono tabular-nums"
              />
            </div>
          </div>
        </div>
      </section>

      {/* Respaldo local JSON */}
      <section className="fluent-panel p-5 space-y-4">
        <div>
          <h2 className="text-sm font-semibold text-[var(--np-text)]">
            Respaldo y portabilidad JSON
          </h2>
          <p className="text-xs text-[var(--np-text-muted)] mt-0.5">
            Guardado en tu navegador: {deviceCount} equipos · {groupCount} grupos ·{' '}
            {credentialProfiles.length} perfiles. Las contraseñas de sesión nunca se exportan.
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2.5 pt-3 border-t border-[var(--np-border)]">
          <button
            type="button"
            onClick={onExportJson}
            className="fluent-focus h-9 px-4 rounded-[6px] text-xs font-medium inline-flex items-center gap-1.5"
            style={{
              backgroundColor: 'var(--np-accent)',
              color: 'var(--np-accent-contrast)',
            }}
          >
            <Download className="w-3.5 h-3.5" aria-hidden="true" />
            Exportar configuración JSON
          </button>

          <button
            type="button"
            onClick={() => fileInputRef.current?.click()}
            className="fluent-control fluent-focus h-9 px-4 text-xs font-medium inline-flex items-center gap-1.5"
          >
            <Upload className="w-3.5 h-3.5" aria-hidden="true" />
            Importar respaldo JSON
          </button>
          <input
            ref={fileInputRef}
            type="file"
            accept="application/json,.json"
            onChange={handleFileChange}
            className="hidden"
          />

          <button
            type="button"
            onClick={onResetDemo}
            className="fluent-control fluent-focus h-9 px-4 text-xs font-medium inline-flex items-center gap-1.5 ml-auto"
          >
            <RotateCcw className="w-3.5 h-3.5" aria-hidden="true" />
            Restablecer datos demo
          </button>
        </div>
      </section>

      {/* Hoja de ruta Windows nativo */}
      <section className="fluent-panel p-5 space-y-2.5">
        <h2 className="text-sm font-semibold text-[var(--np-text)]">
          Arquitectura lista para Windows nativo
        </h2>
        <p className="text-xs text-[var(--np-text-muted)] leading-relaxed">
          Al portar a escritorio con{' '}
          <strong className="text-[var(--np-text)] font-semibold">Rust + Tauri v2</strong> (o{' '}
          <strong className="text-[var(--np-text)] font-semibold">Slint</strong>), los materiales
          Mica/Acrylic se enlazan a Windows DWM, el acento automático se lee de WinRT, las
          contraseñas pasan a{' '}
          <strong className="text-[var(--np-text)] font-semibold">Windows Credential Manager</strong>{' '}
          y la bandeja del sistema mantiene el monitoreo activo en segundo plano con mínimo consumo.
        </p>
      </section>
    </div>
  );
}
