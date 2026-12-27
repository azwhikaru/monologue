import React from "react";
import { Download, Loader2, RefreshCw, RotateCw } from "lucide-react";
import type {
  AppBuildInfo,
  ImeHotkeyMode,
  InterceptionStatus,
  LanguageMode,
  ThemeMode,
  UpdateChannel,
  UpdateCheckResult,
} from "../types";
import { useI18n } from "../i18n";
import { HotkeyRecorder } from "./HotkeyRecorder";

interface SettingsPopoverProps {
  themeMode: ThemeMode;
  language: LanguageMode;
  updateChannel: UpdateChannel;
  buildInfo: AppBuildInfo;
  updateResult: UpdateCheckResult | null;
  updateBusy: "checking" | "updating" | null;
  updateError: string | null;
  imeHotkey?: string[] | null;
  imeHotkeyMode: ImeHotkeyMode;
  interceptionStatus: InterceptionStatus;
  driverBusy: "installing" | "uninstalling" | null;
  screenGlowEnabled: boolean;
  playVoiceCues: boolean;
  autoStart: boolean;
  silentStart: boolean;
  maxHandsfreeSecs: number;
  onChangeTheme: (theme: ThemeMode) => void;
  onChangeLanguage: (language: LanguageMode) => void;
  onChangeUpdateChannel: (channel: UpdateChannel) => void;
  onCheckUpdates: () => void;
  onInstallUpdate: () => void;
  onChangeImeHotkey: (keys: string[] | null, mode: ImeHotkeyMode) => void;
  onInstallDriver: () => void;
  onUninstallDriver: () => void;
  onToggleScreenGlow: (enabled: boolean) => void;
  onChangeAutostart: (autoStart: boolean, silentStart: boolean) => void;
  onChange: (playVoiceCues: boolean, maxHandsfreeSecs: number) => void;
  onReopenWizard: () => void;
}

const DURATION_SECS = [60, 180, 300, 600];

export const SettingsPopover: React.FC<SettingsPopoverProps> = ({
  themeMode,
  language,
  updateChannel,
  buildInfo,
  updateResult,
  updateBusy,
  updateError,
  imeHotkey,
  imeHotkeyMode,
  interceptionStatus,
  driverBusy,
  screenGlowEnabled,
  playVoiceCues,
  autoStart,
  silentStart,
  maxHandsfreeSecs,
  onChangeTheme,
  onChangeLanguage,
  onChangeUpdateChannel,
  onCheckUpdates,
  onInstallUpdate,
  onChangeImeHotkey,
  onInstallDriver,
  onUninstallDriver,
  onToggleScreenGlow,
  onChangeAutostart,
  onChange,
  onReopenWizard,
}) => {
  const { t } = useI18n();

  const themeOptions: { value: ThemeMode; label: string }[] = [
    { value: "System", label: t.settings.themeSystem },
    { value: "Light", label: t.settings.themeLight },
    { value: "Dark", label: t.settings.themeDark },
  ];

  const languageOptions: { value: LanguageMode; label: string }[] = [
    { value: "Auto", label: t.settings.languageAuto },
    { value: "ZhCn", label: "简体中文" },
    { value: "ZhTw", label: "繁體中文" },
    { value: "En", label: "English" },
    { value: "Ja", label: "日本語" },
  ];

  const statusLabel =
    interceptionStatus === "Active"
      ? t.common.active
      : interceptionStatus === "PendingReboot"
        ? t.common.pendingReboot
        : t.common.notInstalled;
  const statusClass =
    interceptionStatus === "Active"
      ? "bg-emerald-50 text-emerald-700 dark:bg-emerald-950/70 dark:text-emerald-300"
      : interceptionStatus === "PendingReboot"
        ? "bg-amber-50 text-amber-700 dark:bg-amber-950/70 dark:text-amber-300"
        : "bg-slate-100 text-slate-500 dark:bg-slate-800 dark:text-slate-400";

  const hasUpdate = updateResult?.status === "UpdateAvailable";
  const versionText =
    buildInfo.channel === "rolling"
      ? `v${buildInfo.version} (${buildInfo.git_sha})`
      : `v${buildInfo.version}`;

  const updateBadge = updateError
    ? { label: t.settings.checkFailed, cls: "bg-rose-50 text-rose-600 dark:bg-rose-950/70 dark:text-rose-400" }
    : hasUpdate
      ? {
          label:
            updateResult?.channel === "Rolling" && updateResult.latest_sha
              ? updateResult.latest_sha
              : updateResult?.latest_version
                ? `v${updateResult.latest_version}`
                : t.settings.updateAvailable,
          cls: "bg-blue-50 text-blue-700 dark:bg-blue-500/15 dark:text-blue-300",
        }
      : updateResult?.status === "UpToDate"
        ? { label: t.settings.upToDate, cls: "bg-emerald-50 text-emerald-700 dark:bg-emerald-950/70 dark:text-emerald-300" }
        : updateResult?.status === "NoRelease"
          ? { label: t.settings.noRelease, cls: "bg-slate-100 text-slate-500 dark:bg-slate-800 dark:text-slate-400" }
          : null;

  return (
    <div className="absolute right-0 mt-2 max-h-[calc(100vh-5rem)] w-72 overflow-y-auto rounded-2xl border border-slate-200 bg-white p-3 shadow-xl shadow-slate-900/10 dark:border-slate-800 dark:bg-slate-900 dark:shadow-black/40">
      <div className="space-y-3.5">
        {/* Language */}
        <div className="flex items-center justify-between gap-2 px-1.5">
          <span className="shrink-0 text-[12px] font-medium text-slate-500 dark:text-slate-400">
            {t.settings.language}
          </span>
          <select
            value={language}
            onChange={(e) => onChangeLanguage(e.target.value as LanguageMode)}
            className="rounded-lg border border-slate-200 bg-slate-50 px-2.5 py-1 text-[12px] font-medium text-slate-800 outline-none transition hover:border-slate-300 focus:border-blue-500 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-100 cursor-pointer"
          >
            {languageOptions.map((opt) => (
              <option key={opt.value} value={opt.value}>
                {opt.label}
              </option>
            ))}
          </select>
        </div>

        {/* Theme mode */}
        <div className="px-1.5">
          <div className="mb-1.5 text-[11.5px] font-medium text-slate-500 dark:text-slate-400">
            {t.settings.appearance}
          </div>
          <div className="grid grid-cols-3 gap-1 rounded-xl bg-slate-100 p-0.5 dark:bg-slate-800">
            {themeOptions.map((opt) => {
              const active = themeMode === opt.value;
              return (
                <button
                  key={opt.value}
                  type="button"
                  onClick={() => onChangeTheme(opt.value)}
                  className={[
                    "rounded-lg py-1 text-[11.5px] font-semibold transition cursor-pointer",
                    active
                      ? "bg-white text-slate-900 shadow-sm dark:bg-slate-700 dark:text-slate-100"
                      : "text-slate-500 hover:text-slate-800 dark:text-slate-400 dark:hover:text-slate-200",
                  ].join(" ")}
                >
                  {opt.label}
                </button>
              );
            })}
          </div>
        </div>

        {/* IME hotkey */}
        <div className="space-y-1.5 px-1.5">
          <div className="text-[11.5px] font-medium text-slate-500 dark:text-slate-400">
            {t.settings.imeHotkey}
          </div>
          <HotkeyRecorder
            compact
            value={imeHotkey}
            onChange={(keys) => onChangeImeHotkey(keys, imeHotkeyMode)}
          />
          <div className="grid grid-cols-2 gap-1 rounded-xl bg-slate-100 p-0.5 dark:bg-slate-800">
            <button
              type="button"
              onClick={() => onChangeImeHotkey(imeHotkey ?? null, "Hold")}
              className={[
                "rounded-lg py-1 text-[11.5px] font-semibold transition cursor-pointer",
                imeHotkeyMode === "Hold"
                  ? "bg-white text-slate-900 shadow-sm dark:bg-slate-700 dark:text-slate-100"
                  : "text-slate-500 hover:text-slate-800 dark:text-slate-400 dark:hover:text-slate-200",
              ].join(" ")}
            >
              {t.settings.imeHold}
            </button>
            <button
              type="button"
              onClick={() => onChangeImeHotkey(imeHotkey ?? null, "Tap")}
              className={[
                "rounded-lg py-1 text-[11.5px] font-semibold transition cursor-pointer",
                imeHotkeyMode === "Tap"
                  ? "bg-white text-slate-900 shadow-sm dark:bg-slate-700 dark:text-slate-100"
                  : "text-slate-500 hover:text-slate-800 dark:text-slate-400 dark:hover:text-slate-200",
              ].join(" ")}
            >
              {t.settings.imeTap}
            </button>
          </div>
        </div>

        {/* Keyboard driver */}
        <div className="flex items-center justify-between gap-2 px-1.5">
          <div className="flex items-center gap-2">
            <span className="text-[12.5px] font-medium text-slate-700 dark:text-slate-200">
              {t.settings.keyDriver}
            </span>
            <span className={`rounded-md px-1.5 py-0.5 text-[10.5px] font-semibold ${statusClass}`}>
              {statusLabel}
            </span>
          </div>
          {interceptionStatus === "NotInstalled" ? (
            <button
              type="button"
              disabled={driverBusy !== null}
              onClick={onInstallDriver}
              className="inline-flex items-center gap-1 rounded-lg bg-slate-900 px-2.5 py-1 text-[11.5px] font-semibold text-white transition hover:bg-slate-800 disabled:opacity-50 dark:bg-slate-100 dark:text-slate-900 dark:hover:bg-white cursor-pointer"
            >
              {driverBusy === "installing" && <Loader2 className="h-3 w-3 animate-spin" />}
              <span>{driverBusy === "installing" ? t.common.installing : t.common.install}</span>
            </button>
          ) : (
            <button
              type="button"
              disabled={driverBusy !== null}
              onClick={onUninstallDriver}
              className="inline-flex items-center gap-1 rounded-lg border border-slate-200 bg-white px-2.5 py-1 text-[11.5px] font-medium text-slate-600 transition hover:border-rose-200 hover:bg-rose-50 hover:text-rose-600 disabled:opacity-50 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-300 dark:hover:border-rose-800 dark:hover:bg-rose-950/60 dark:hover:text-rose-400 cursor-pointer"
            >
              {driverBusy === "uninstalling" && <Loader2 className="h-3 w-3 animate-spin" />}
              <span>{driverBusy === "uninstalling" ? t.common.uninstalling : t.common.uninstall}</span>
            </button>
          )}
        </div>

        {/* Screen glow toggle */}
        <label className="flex cursor-pointer items-center justify-between rounded-xl px-1.5 py-1.5 hover:bg-slate-50 dark:hover:bg-slate-800/70">
          <span className="text-[12.5px] font-medium text-slate-700 dark:text-slate-200">
            {t.settings.screenGlow}
          </span>
          <input
            type="checkbox"
            checked={screenGlowEnabled}
            onChange={(e) => onToggleScreenGlow(e.target.checked)}
            className="h-4 w-4 accent-blue-600"
          />
        </label>

        {/* Voice cues toggle */}
        <label className="flex cursor-pointer items-center justify-between rounded-xl px-1.5 py-1.5 hover:bg-slate-50 dark:hover:bg-slate-800/70">
          <span className="text-[12.5px] font-medium text-slate-700 dark:text-slate-200">
            {t.settings.voiceCues}
          </span>
          <input
            type="checkbox"
            checked={playVoiceCues}
            onChange={(e) => onChange(e.target.checked, maxHandsfreeSecs)}
            className="h-4 w-4 accent-blue-600"
          />
        </label>

        {/* Autostart toggles */}
        <div className="space-y-0.5">
          <label className="flex cursor-pointer items-center justify-between rounded-xl px-1.5 py-1.5 hover:bg-slate-50 dark:hover:bg-slate-800/70">
            <span className="text-[12.5px] font-medium text-slate-700 dark:text-slate-200">
              {t.settings.autoStart}
            </span>
            <input
              type="checkbox"
              checked={autoStart}
              onChange={(e) => onChangeAutostart(e.target.checked, silentStart)}
              className="h-4 w-4 accent-blue-600"
            />
          </label>
          <label
            className={[
              "flex items-center justify-between rounded-xl px-1.5 py-1.5",
              autoStart
                ? "cursor-pointer hover:bg-slate-50 dark:hover:bg-slate-800/70"
                : "opacity-45 cursor-not-allowed",
            ].join(" ")}
          >
            <span className="text-[12.5px] font-medium text-slate-700 dark:text-slate-200">
              {t.settings.silentStart}
            </span>
            <input
              type="checkbox"
              disabled={!autoStart}
              checked={silentStart}
              onChange={(e) => onChangeAutostart(autoStart, e.target.checked)}
              className="h-4 w-4 accent-blue-600"
            />
          </label>
        </div>

        {/* Hands-free max duration */}
        <div className="px-1.5">
          <div className="mb-1.5 text-[11.5px] font-medium text-slate-500 dark:text-slate-400">
            {t.settings.maxHandsFree}
          </div>
          <div className="grid grid-cols-4 gap-1 rounded-xl bg-slate-100 p-0.5 dark:bg-slate-800">
            {DURATION_SECS.map((secs) => {
              const active = maxHandsfreeSecs === secs;
              return (
                <button
                  key={secs}
                  type="button"
                  onClick={() => onChange(playVoiceCues, secs)}
                  className={[
                    "rounded-lg py-1 text-[11.5px] font-semibold transition cursor-pointer",
                    active
                      ? "bg-white text-slate-900 shadow-sm dark:bg-slate-700 dark:text-slate-100"
                      : "text-slate-500 hover:text-slate-800 dark:text-slate-400 dark:hover:text-slate-200",
                  ].join(" ")}
                >
                  {t.settings.minuteShort(secs / 60)}
                </button>
              );
            })}
          </div>
        </div>

        {/* Updates */}
        <div className="space-y-2 border-t border-slate-100 px-1.5 pt-3 dark:border-slate-800">
          <div className="flex items-center justify-between gap-2">
            <span className="text-[11.5px] font-medium text-slate-500 dark:text-slate-400">
              {t.settings.updates}
            </span>
            <span className="text-[11px] font-medium tabular-nums text-slate-400 dark:text-slate-500">
              {versionText}
            </span>
          </div>

          <div className="grid grid-cols-2 gap-1 rounded-xl bg-slate-100 p-0.5 dark:bg-slate-800">
            <button
              type="button"
              onClick={() => onChangeUpdateChannel("Stable")}
              className={[
                "rounded-lg py-1 text-[11.5px] font-semibold transition cursor-pointer",
                updateChannel === "Stable"
                  ? "bg-white text-slate-900 shadow-sm dark:bg-slate-700 dark:text-slate-100"
                  : "text-slate-500 hover:text-slate-800 dark:text-slate-400 dark:hover:text-slate-200",
              ].join(" ")}
            >
              {t.settings.channelStable}
            </button>
            <button
              type="button"
              onClick={() => onChangeUpdateChannel("Rolling")}
              className={[
                "rounded-lg py-1 text-[11.5px] font-semibold transition cursor-pointer",
                updateChannel === "Rolling"
                  ? "bg-white text-slate-900 shadow-sm dark:bg-slate-700 dark:text-slate-100"
                  : "text-slate-500 hover:text-slate-800 dark:text-slate-400 dark:hover:text-slate-200",
              ].join(" ")}
            >
              {t.settings.channelRolling}
            </button>
          </div>

          <div className="flex items-center justify-between gap-2">
            <div className="min-w-0">
              {updateBadge && (
                <span className={`inline-block truncate rounded-md px-1.5 py-0.5 text-[10.5px] font-semibold ${updateBadge.cls}`}>
                  {updateBadge.label}
                </span>
              )}
            </div>

            {hasUpdate ? (
              <button
                type="button"
                disabled={updateBusy !== null}
                onClick={onInstallUpdate}
                className="inline-flex shrink-0 items-center gap-1 rounded-lg bg-blue-600 px-2.5 py-1 text-[11.5px] font-semibold text-white transition hover:bg-blue-700 disabled:opacity-50 cursor-pointer"
              >
                {updateBusy === "updating" ? (
                  <Loader2 className="h-3 w-3 animate-spin" />
                ) : (
                  <Download className="h-3 w-3" />
                )}
                <span>{updateBusy === "updating" ? t.settings.updating : t.settings.updateNow}</span>
              </button>
            ) : (
              <button
                type="button"
                disabled={updateBusy !== null}
                onClick={onCheckUpdates}
                className="inline-flex shrink-0 items-center gap-1 rounded-lg border border-slate-200 bg-white px-2.5 py-1 text-[11.5px] font-medium text-slate-600 transition hover:bg-slate-50 hover:text-slate-900 disabled:opacity-50 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-300 dark:hover:bg-slate-700 cursor-pointer"
              >
                <RefreshCw className={`h-3 w-3 ${updateBusy === "checking" ? "animate-spin" : ""}`} />
                <span>{updateBusy === "checking" ? t.settings.checking : t.settings.checkUpdates}</span>
              </button>
            )}
          </div>
        </div>
      </div>

      <div className="my-2.5 border-t border-slate-100 dark:border-slate-800" />

      <button
        type="button"
        onClick={onReopenWizard}
        className="flex w-full items-center gap-2 rounded-xl px-2 py-2 text-left text-[12.5px] font-medium text-slate-600 transition hover:bg-slate-50 hover:text-slate-900 dark:text-slate-300 dark:hover:bg-slate-800 dark:hover:text-white cursor-pointer"
      >
        <RotateCw className="h-3.5 w-3.5" />
        <span>{t.settings.rerunWizard}</span>
      </button>
    </div>
  );
};
