import React, { useEffect, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  Bluetooth,
  Check,
  ChevronRight,
  ExternalLink,
  Keyboard,
  Loader2,
  Mic,
  RefreshCw,
  RotateCw,
  Volume2,
  Hand,
  Radio,
} from "lucide-react";
import { BatteryIcon } from "./BatteryIcon";
import { useI18n } from "../i18n";
import type {
  AudioPreference,
  DiscoveredRemote,
  InterceptionStatus,
  RemoteStatus,
  VirtualMicStatus,
  VoiceMode,
  VoiceStateEvent,
} from "../types";

interface SetupWizardProps {
  audio: VirtualMicStatus;
  remote: RemoteStatus;
  voiceMode: VoiceMode;
  voiceState: VoiceStateEvent;
  interceptionStatus: InterceptionStatus;
  driverBusy: "installing" | "uninstalling" | null;
  onRefreshAudio: () => Promise<void>;
  onSelectAudio: (pref: AudioPreference) => Promise<void>;
  onTestAudio: () => Promise<void>;
  onScanRemotes: () => Promise<DiscoveredRemote[]>;
  onConnectRemote: (id: string, name?: string) => Promise<void>;
  onSelectVoiceMode: (mode: VoiceMode) => Promise<void>;
  onInstallDriver: () => Promise<string | null>;
  onUninstallDriver: () => Promise<string | null>;
  onFinish: () => Promise<void>;
}

const STEAM_URL = "https://store.steampowered.com/about/";
const VBCABLE_URL = "https://vb-audio.com/Cable/";

export const SetupWizard: React.FC<SetupWizardProps> = ({
  audio,
  remote,
  voiceMode,
  voiceState,
  interceptionStatus,
  driverBusy,
  onRefreshAudio,
  onSelectAudio,
  onTestAudio,
  onScanRemotes,
  onConnectRemote,
  onSelectVoiceMode,
  onInstallDriver,
  onUninstallDriver,
  onFinish,
}) => {
  const { t } = useI18n();
  const [step, setStep] = useState<1 | 2 | 3 | 4>(1);
  const [scanning, setScanning] = useState(false);
  const [devices, setDevices] = useState<DiscoveredRemote[]>([]);
  const [refreshingAudio, setRefreshingAudio] = useState(false);
  const [driverError, setDriverError] = useState<string | null>(null);

  const hasSteam = Boolean(audio.steam_device);
  const hasVb = Boolean(audio.vbcable_device);
  const hasAnyMic = hasSteam || hasVb;

  useEffect(() => {
    if (step === 2) {
      handleScan();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [step]);

  const handleRefreshAudio = async () => {
    setRefreshingAudio(true);
    try {
      await onRefreshAudio();
    } finally {
      setRefreshingAudio(false);
    }
  };

  const handleScan = async () => {
    setScanning(true);
    try {
      const list = await onScanRemotes();
      setDevices(list);
    } finally {
      setScanning(false);
    }
  };

  const handleInstall = async () => {
    setDriverError(null);
    const err = await onInstallDriver();
    if (err) setDriverError(err);
  };

  const handleUninstall = async () => {
    setDriverError(null);
    const err = await onUninstallDriver();
    if (err) setDriverError(err);
  };

  const levelPct = Math.round(Math.min(1, Math.max(0, voiceState.level)) * 100);

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-slate-900/35 p-4 backdrop-blur-sm dark:bg-black/60">
      <div className="flex w-full max-w-[540px] flex-col overflow-hidden rounded-3xl border border-slate-200/90 bg-white shadow-2xl shadow-slate-900/15 dark:border-slate-800 dark:bg-slate-900 dark:shadow-black/50">
        {/* Progress Header */}
        <div className="flex items-center justify-between border-b border-slate-100 px-7 py-5 dark:border-slate-800">
          <div className="flex items-center gap-2.5">
            <div className="flex h-8 w-8 items-center justify-center rounded-xl bg-slate-900 text-white dark:bg-slate-100 dark:text-slate-900">
              <Mic className="h-4 w-4" />
            </div>
            <span className="text-[15px] font-semibold tracking-tight text-slate-900 dark:text-slate-100">
              {step === 1
                ? t.wizard.stepAudio
                : step === 2
                  ? t.wizard.stepRemote
                  : step === 3
                    ? t.wizard.stepVoice
                    : t.wizard.stepDriver}
            </span>
          </div>
          <div className="flex items-center gap-1.5">
            {[1, 2, 3, 4].map((i) => (
              <span
                key={i}
                className={[
                  "h-1.5 rounded-full transition-all",
                  step === i
                    ? "w-6 bg-slate-900 dark:bg-slate-100"
                    : i < step
                      ? "w-2 bg-blue-600 dark:bg-blue-500"
                      : "w-2 bg-slate-200 dark:bg-slate-700",
                ].join(" ")}
              />
            ))}
          </div>
        </div>

        {/* Step Content */}
        <div className="min-h-[300px] px-7 py-6">
          {step === 1 && (
            <div className="space-y-3">
              {/* Steam Streaming Microphone (Priority 1) */}
              <button
                type="button"
                disabled={!hasSteam}
                onClick={() => hasSteam && onSelectAudio("Steam")}
                className={[
                  "flex w-full items-center justify-between rounded-2xl border p-4 text-left transition",
                  hasSteam
                    ? audio.active_id === audio.steam_device?.id
                      ? "border-blue-600 bg-blue-50/60 dark:border-blue-500 dark:bg-blue-500/15 cursor-pointer"
                      : "border-slate-200 bg-white hover:border-slate-300 dark:border-slate-800 dark:bg-slate-800/60 dark:hover:border-slate-700 cursor-pointer"
                    : "border-dashed border-slate-200 bg-slate-50/70 dark:border-slate-800 dark:bg-slate-800/30",
                ].join(" ")}
              >
                <div className="flex items-center gap-3">
                  <div
                    className={[
                      "flex h-10 w-10 items-center justify-center rounded-xl",
                      hasSteam
                        ? "bg-emerald-50 text-emerald-600 dark:bg-emerald-950/70 dark:text-emerald-400"
                        : "bg-slate-200/70 text-slate-400 dark:bg-slate-800 dark:text-slate-500",
                    ].join(" ")}
                  >
                    {hasSteam ? <Check className="h-5 w-5" /> : <Volume2 className="h-5 w-5" />}
                  </div>
                  <div>
                    <div className="text-[14px] font-semibold text-slate-900 dark:text-slate-100">
                      Steam Streaming Microphone
                    </div>
                    <div className="text-[12px] font-medium text-slate-500 dark:text-slate-400">
                      {hasSteam ? t.audio.priorityRecommended : t.common.notInstalled}
                    </div>
                  </div>
                </div>
                {!hasSteam && (
                  <span
                    role="button"
                    tabIndex={0}
                    onClick={(e) => {
                      e.stopPropagation();
                      openUrl(STEAM_URL);
                    }}
                    className="inline-flex items-center gap-1 rounded-xl border border-slate-200 bg-white px-3 py-1.5 text-[12px] font-medium text-slate-700 hover:bg-slate-50 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-200 dark:hover:bg-slate-700 cursor-pointer"
                  >
                    <span>{t.audio.installSteam}</span>
                    <ExternalLink className="h-3 w-3" />
                  </span>
                )}
              </button>

              {/* VB-CABLE (Priority 2) */}
              <button
                type="button"
                disabled={!hasVb}
                onClick={() => hasVb && onSelectAudio("VbCable")}
                className={[
                  "flex w-full items-center justify-between rounded-2xl border p-4 text-left transition",
                  hasVb
                    ? audio.active_id === audio.vbcable_device?.id
                      ? "border-blue-600 bg-blue-50/60 dark:border-blue-500 dark:bg-blue-500/15 cursor-pointer"
                      : "border-slate-200 bg-white hover:border-slate-300 dark:border-slate-800 dark:bg-slate-800/60 dark:hover:border-slate-700 cursor-pointer"
                    : "border-dashed border-slate-200 bg-slate-50/70 dark:border-slate-800 dark:bg-slate-800/30",
                ].join(" ")}
              >
                <div className="flex items-center gap-3">
                  <div
                    className={[
                      "flex h-10 w-10 items-center justify-center rounded-xl",
                      hasVb
                        ? "bg-emerald-50 text-emerald-600 dark:bg-emerald-950/70 dark:text-emerald-400"
                        : "bg-slate-200/70 text-slate-400 dark:bg-slate-800 dark:text-slate-500",
                    ].join(" ")}
                  >
                    {hasVb ? <Check className="h-5 w-5" /> : <Volume2 className="h-5 w-5" />}
                  </div>
                  <div>
                    <div className="text-[14px] font-semibold text-slate-900 dark:text-slate-100">
                      VB-CABLE
                    </div>
                    <div className="text-[12px] font-medium text-slate-500 dark:text-slate-400">
                      {hasVb ? t.audio.ready : t.common.notInstalled}
                    </div>
                  </div>
                </div>
                {!hasVb && (
                  <span
                    role="button"
                    tabIndex={0}
                    onClick={(e) => {
                      e.stopPropagation();
                      openUrl(VBCABLE_URL);
                    }}
                    className="inline-flex items-center gap-1 rounded-xl border border-slate-200 bg-white px-3 py-1.5 text-[12px] font-medium text-slate-700 hover:bg-slate-50 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-200 dark:hover:bg-slate-700 cursor-pointer"
                  >
                    <span>{t.audio.downloadVbCable}</span>
                    <ExternalLink className="h-3 w-3" />
                  </span>
                )}
              </button>

              <div className="flex items-center justify-end gap-2 pt-2">
                <button
                  type="button"
                  onClick={handleRefreshAudio}
                  className="inline-flex items-center gap-1.5 rounded-xl border border-slate-200 px-3.5 py-2 text-[12.5px] font-medium text-slate-700 hover:bg-slate-50 dark:border-slate-700 dark:text-slate-200 dark:hover:bg-slate-800 cursor-pointer"
                >
                  <RefreshCw className={`h-3.5 w-3.5 ${refreshingAudio ? "animate-spin" : ""}`} />
                  <span>{t.audio.redetect}</span>
                </button>
                {hasAnyMic && (
                  <button
                    type="button"
                    onClick={onTestAudio}
                    className="inline-flex items-center gap-1.5 rounded-xl border border-slate-200 px-3.5 py-2 text-[12.5px] font-medium text-slate-700 hover:bg-slate-50 dark:border-slate-700 dark:text-slate-200 dark:hover:bg-slate-800 cursor-pointer"
                  >
                    <Volume2 className="h-3.5 w-3.5" />
                    <span>{t.audio.testTone}</span>
                  </button>
                )}
              </div>
            </div>
          )}

          {step === 2 && (
            <div className="space-y-4">
              {/* Visual Pairing Cue */}
              <div className="flex items-center justify-center gap-3 rounded-2xl bg-slate-50 py-4 dark:bg-slate-800/60">
                <span className="inline-flex h-9 min-w-[52px] items-center justify-center rounded-full border border-slate-200 bg-white px-3 text-[12px] font-semibold text-slate-700 shadow-sm dark:border-slate-700 dark:bg-slate-900 dark:text-slate-200">
                  {t.remote.backKey}
                </span>
                <span className="text-[14px] font-bold text-slate-300 dark:text-slate-600">+</span>
                <span className="inline-flex h-9 min-w-[52px] items-center justify-center rounded-full border border-slate-200 bg-white px-3 text-[12px] font-semibold text-slate-700 shadow-sm dark:border-slate-700 dark:bg-slate-900 dark:text-slate-200">
                  {t.remote.homeKey}
                </span>
              </div>

              {/* Remote List */}
              <div className="space-y-2">
                {devices.length === 0 && !scanning && (
                  <div className="flex flex-col items-center justify-center gap-2 rounded-2xl border border-dashed border-slate-200 py-8 text-slate-400 dark:border-slate-700 dark:text-slate-500">
                    <Bluetooth className="h-6 w-6" />
                    <span className="text-[13px]">{t.remote.notFound}</span>
                  </div>
                )}

                {devices.map((dev) => {
                  const isCurrent = remote.device_id === dev.id && remote.connected;
                  const isConnecting = remote.device_id === dev.id && remote.connecting;
                  return (
                    <div
                      key={dev.id}
                      className={[
                        "flex items-center justify-between rounded-2xl border px-4 py-3.5",
                        isCurrent
                          ? "border-emerald-500/60 bg-emerald-50/40 dark:bg-emerald-950/40"
                          : "border-slate-200 bg-white dark:border-slate-800 dark:bg-slate-800/60",
                      ].join(" ")}
                    >
                      <div className="flex items-center gap-3">
                        <div
                          className={[
                            "flex h-9 w-9 items-center justify-center rounded-xl",
                            isCurrent
                              ? "bg-emerald-100 text-emerald-700 dark:bg-emerald-900/70 dark:text-emerald-300"
                              : "bg-slate-100 text-slate-600 dark:bg-slate-800 dark:text-slate-300",
                          ].join(" ")}
                        >
                          <Bluetooth className="h-4 w-4" />
                        </div>
                        <div>
                          <div className="text-[13.5px] font-semibold text-slate-900 dark:text-slate-100">
                            {dev.name}
                          </div>
                          <div className="flex items-center gap-2 text-[11.5px] text-slate-500 dark:text-slate-400">
                            <span>{dev.paired ? t.common.paired : t.common.unpaired}</span>
                            {isCurrent && remote.battery != null && (
                              <span className="inline-flex items-center gap-0.5 text-emerald-700 dark:text-emerald-400">
                                <BatteryIcon level={remote.battery} className="h-3.5 w-3.5" />
                                {remote.battery}%
                              </span>
                            )}
                          </div>
                        </div>
                      </div>
                      <button
                        type="button"
                        disabled={isCurrent || isConnecting}
                        onClick={() => onConnectRemote(dev.id, dev.name)}
                        className={[
                          "rounded-xl px-3.5 py-1.5 text-[12.5px] font-semibold transition cursor-pointer",
                          isCurrent
                            ? "bg-emerald-600 text-white"
                            : "bg-slate-900 text-white hover:bg-slate-800 disabled:opacity-60 dark:bg-slate-100 dark:text-slate-900 dark:hover:bg-white",
                        ].join(" ")}
                      >
                        {isCurrent ? t.common.connected : isConnecting ? `${t.common.connecting}...` : t.common.connect}
                      </button>
                    </div>
                  );
                })}
              </div>

              {remote.error && (
                <div className="rounded-xl bg-rose-50 px-3.5 py-2 text-[12.5px] text-rose-600 dark:bg-rose-950/60 dark:text-rose-400">
                  {remote.error}
                </div>
              )}

              <div className="flex justify-end">
                <button
                  type="button"
                  onClick={handleScan}
                  disabled={scanning}
                  className="inline-flex items-center gap-1.5 rounded-xl border border-slate-200 px-3.5 py-2 text-[12.5px] font-medium text-slate-700 hover:bg-slate-50 dark:border-slate-700 dark:text-slate-200 dark:hover:bg-slate-800 cursor-pointer disabled:opacity-60"
                >
                  <RefreshCw className={`h-3.5 w-3.5 ${scanning ? "animate-spin" : ""}`} />
                  <span>{scanning ? `${t.remote.scanning}...` : t.remote.rescan}</span>
                </button>
              </div>
            </div>
          )}

          {step === 3 && (
            <div className="space-y-5">
              <div className="grid grid-cols-2 gap-3">
                <button
                  type="button"
                  onClick={() => onSelectVoiceMode("HoldToTalk")}
                  className={[
                    "flex flex-col items-center gap-3 rounded-2xl border p-6 transition cursor-pointer",
                    voiceMode === "HoldToTalk"
                      ? "border-slate-900 bg-slate-900 text-white shadow-lg shadow-slate-900/15 dark:border-slate-100 dark:bg-slate-100 dark:text-slate-900"
                      : "border-slate-200 bg-white text-slate-700 hover:border-slate-300 dark:border-slate-800 dark:bg-slate-800/60 dark:text-slate-200 dark:hover:border-slate-700",
                  ].join(" ")}
                >
                  <Hand className="h-6 w-6" />
                  <span className="text-[14px] font-semibold">{t.topbar.holdToTalk}</span>
                </button>

                <button
                  type="button"
                  onClick={() => onSelectVoiceMode("HandsFreeToggle")}
                  className={[
                    "flex flex-col items-center gap-3 rounded-2xl border p-6 transition cursor-pointer",
                    voiceMode === "HandsFreeToggle"
                      ? "border-slate-900 bg-slate-900 text-white shadow-lg shadow-slate-900/15 dark:border-slate-100 dark:bg-slate-100 dark:text-slate-900"
                      : "border-slate-200 bg-white text-slate-700 hover:border-slate-300 dark:border-slate-800 dark:bg-slate-800/60 dark:text-slate-200 dark:hover:border-slate-700",
                  ].join(" ")}
                >
                  <Radio className="h-6 w-6" />
                  <span className="text-[14px] font-semibold">{t.topbar.handsFree}</span>
                </button>
              </div>

              {/* Live Audio Level Bar */}
              <div className="space-y-2 rounded-2xl border border-slate-200 bg-slate-50/70 p-4 dark:border-slate-800 dark:bg-slate-800/50">
                <div className="flex items-center justify-between text-[12px] font-medium">
                  <span className="inline-flex items-center gap-1.5 text-slate-600 dark:text-slate-300">
                    <span
                      className={`h-2 w-2 rounded-full ${voiceState.active ? "bg-blue-600 dark:bg-blue-500" : "bg-slate-300 dark:bg-slate-600"}`}
                    />
                    {voiceState.active ? t.wizard.capturing : t.wizard.pressVoiceToTest}
                  </span>
                  <span className="tabular-nums text-slate-400 dark:text-slate-500">{levelPct}%</span>
                </div>
                <div className="h-2 w-full overflow-hidden rounded-full bg-slate-200 dark:bg-slate-700">
                  <div
                    className="h-full rounded-full bg-blue-600 transition-all duration-75 dark:bg-blue-500"
                    style={{ width: `${levelPct}%` }}
                  />
                </div>
              </div>
            </div>
          )}
          {step === 4 && (
            <div className="space-y-4">
              <div
                className={[
                  "flex items-center justify-between rounded-2xl border p-4",
                  interceptionStatus === "Active"
                    ? "border-emerald-500/60 bg-emerald-50/40 dark:bg-emerald-950/40"
                    : interceptionStatus === "PendingReboot"
                      ? "border-amber-400/70 bg-amber-50/50 dark:border-amber-700 dark:bg-amber-950/40"
                      : "border-slate-200 bg-white dark:border-slate-800 dark:bg-slate-800/60",
                ].join(" ")}
              >
                <div className="flex items-center gap-3">
                  <div
                    className={[
                      "flex h-10 w-10 items-center justify-center rounded-xl",
                      interceptionStatus === "Active"
                        ? "bg-emerald-100 text-emerald-700 dark:bg-emerald-900/70 dark:text-emerald-300"
                        : interceptionStatus === "PendingReboot"
                          ? "bg-amber-100 text-amber-700 dark:bg-amber-900/70 dark:text-amber-300"
                          : "bg-slate-100 text-slate-600 dark:bg-slate-800 dark:text-slate-300",
                    ].join(" ")}
                  >
                    {interceptionStatus === "Active" ? (
                      <Check className="h-5 w-5" />
                    ) : interceptionStatus === "PendingReboot" ? (
                      <RotateCw className="h-5 w-5" />
                    ) : (
                      <Keyboard className="h-5 w-5" />
                    )}
                  </div>
                  <div>
                    <div className="text-[14px] font-semibold text-slate-900 dark:text-slate-100">
                      Interception
                    </div>
                    <div className="text-[12px] font-medium text-slate-500 dark:text-slate-400">
                      {interceptionStatus === "Active"
                        ? t.common.active
                        : interceptionStatus === "PendingReboot"
                          ? t.wizard.needsReboot
                          : t.common.optional}
                    </div>
                  </div>
                </div>

                {interceptionStatus === "NotInstalled" ? (
                  <button
                    type="button"
                    disabled={driverBusy !== null}
                    onClick={handleInstall}
                    className="inline-flex items-center gap-1.5 rounded-xl bg-slate-900 px-3.5 py-2 text-[12.5px] font-semibold text-white transition hover:bg-slate-800 disabled:opacity-60 dark:bg-slate-100 dark:text-slate-900 dark:hover:bg-white cursor-pointer"
                  >
                    {driverBusy === "installing" && (
                      <Loader2 className="h-3.5 w-3.5 animate-spin" />
                    )}
                    <span>{driverBusy === "installing" ? `${t.common.installing}...` : t.wizard.downloadAndInstall}</span>
                  </button>
                ) : (
                  <button
                    type="button"
                    disabled={driverBusy !== null}
                    onClick={handleUninstall}
                    className="inline-flex items-center gap-1.5 rounded-xl border border-slate-200 bg-white px-3.5 py-2 text-[12.5px] font-medium text-slate-600 transition hover:border-rose-200 hover:bg-rose-50 hover:text-rose-600 disabled:opacity-60 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-300 dark:hover:border-rose-800 dark:hover:bg-rose-950/60 dark:hover:text-rose-400 cursor-pointer"
                  >
                    {driverBusy === "uninstalling" && (
                      <Loader2 className="h-3.5 w-3.5 animate-spin" />
                    )}
                    <span>{driverBusy === "uninstalling" ? `${t.common.uninstalling}...` : t.common.uninstall}</span>
                  </button>
                )}
              </div>

              {driverError && (
                <div className="rounded-xl bg-rose-50 px-3.5 py-2 text-[12.5px] text-rose-600 dark:bg-rose-950/60 dark:text-rose-400">
                  {driverError}
                </div>
              )}
            </div>
          )}
        </div>

        {/* Footer Navigation */}
        <div className="flex items-center justify-between border-t border-slate-100 bg-slate-50/60 px-7 py-4 dark:border-slate-800 dark:bg-slate-900/80">
          <button
            type="button"
            onClick={() => (step === 1 ? onFinish() : setStep((s) => (s - 1) as 1 | 2 | 3 | 4))}
            className="rounded-xl px-3.5 py-2 text-[13px] font-medium text-slate-500 hover:bg-slate-200/60 hover:text-slate-800 dark:text-slate-400 dark:hover:bg-slate-800 dark:hover:text-slate-200 cursor-pointer"
          >
            {step === 1 ? t.common.skip : t.common.prev}
          </button>

          {step < 4 ? (
            <button
              type="button"
              onClick={() => setStep((s) => (s + 1) as 1 | 2 | 3 | 4)}
              className="inline-flex items-center gap-1 rounded-xl bg-slate-900 px-5 py-2 text-[13px] font-semibold text-white hover:bg-slate-800 dark:bg-slate-100 dark:text-slate-900 dark:hover:bg-white cursor-pointer"
            >
              <span>{t.common.next}</span>
              <ChevronRight className="h-4 w-4" />
            </button>
          ) : (
            <button
              type="button"
              onClick={onFinish}
              className="inline-flex items-center gap-1 rounded-xl bg-blue-600 px-5 py-2 text-[13px] font-semibold text-white hover:bg-blue-700 cursor-pointer"
            >
              <span>{interceptionStatus === "NotInstalled" ? t.common.skip : t.common.done}</span>
            </button>
          )}
        </div>
      </div>
    </div>
  );
};
