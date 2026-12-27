import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  Bluetooth,
  ExternalLink,
  Headphones,
  Mic,
  RefreshCw,
  RotateCcw,
  Shield,
  SlidersHorizontal,
  Volume2,
} from "lucide-react";
import type {
  AppSnapshot,
  AudioPreference,
  ButtonMapping,
  DiscoveredRemote,
  ImeHotkeyMode,
  InterceptionStatus,
  LanguageMode,
  RemoteButton,
  RemoteButtonEvent,
  RemoteStatus,
  ThemeMode,
  UpdateChannel,
  UpdateCheckResult,
  VirtualMicStatus,
  VoiceMode,
  VoiceStateEvent,
} from "./types";
import { I18nProvider, useI18n } from "./i18n";
import { RemoteDiagram } from "./components/RemoteDiagram";
import { MappingEditor } from "./components/MappingEditor";
import { SetupWizard } from "./components/SetupWizard";
import { RemotePopover } from "./components/RemotePopover";
import { SettingsPopover } from "./components/SettingsPopover";
import { BatteryIcon } from "./components/BatteryIcon";

const STEAM_URL = "https://store.steampowered.com/about/";
const VBCABLE_URL = "https://vb-audio.com/Cable/";

interface FeedbackToast {
  tone: "blue" | "slate" | "amber" | "emerald";
  text: string;
  badge?: string;
}

export default function App() {
  const [snapshot, setSnapshot] = useState<AppSnapshot | null>(null);

  useEffect(() => {
    let cancelled = false;
    (async () => {
      for (let attempt = 0; attempt < 6; attempt++) {
        try {
          const data = await invoke<AppSnapshot>("get_app_state");
          if (!cancelled) setSnapshot(data);
          return;
        } catch (err) {
          if (attempt === 5) {
            console.error("Failed to load app state:", err);
            return;
          }
          await new Promise((r) => window.setTimeout(r, 150));
        }
      }
    })();
    return () => {
      cancelled = true;
    };
  }, []);

  if (!snapshot) {
    return <div className="studio-grid h-screen w-screen" />;
  }

  return (
    <I18nProvider mode={snapshot.config.language ?? "Auto"}>
      <AppContent snapshot={snapshot} setSnapshot={setSnapshot} />
    </I18nProvider>
  );
}

interface AppContentProps {
  snapshot: AppSnapshot;
  setSnapshot: React.Dispatch<React.SetStateAction<AppSnapshot | null>>;
}

function AppContent({ snapshot, setSnapshot }: AppContentProps) {
  const { locale, t, buttonLabel, summarizeAction, formatAudioDeviceLabel } = useI18n();
  const [showWizard, setShowWizard] = useState(() => !snapshot.config.wizard_completed);
  const [selectedButton, setSelectedButton] = useState<RemoteButton | null>(null);
  const [hoveredButton, setHoveredButton] = useState<RemoteButton | null>(null);
  const [pressedButtons, setPressedButtons] = useState<Set<RemoteButton>>(new Set());
  const [pulsedButtons, setPulsedButtons] = useState<Set<RemoteButton>>(new Set());
  const [lastRawEvent, setLastRawEvent] = useState<RemoteButtonEvent | null>(null);
  const [feedback, setFeedback] = useState<FeedbackToast | null>(null);
  const [voiceState, setVoiceState] = useState<VoiceStateEvent>({
    active: false,
    hands_free: false,
    level: 0,
  });

  const [openMenu, setOpenMenu] = useState<"remote" | "audio" | "settings" | null>(null);
  const [refreshingAudio, setRefreshingAudio] = useState(false);
  const [driverBusy, setDriverBusy] = useState<"installing" | "uninstalling" | null>(null);
  const [updateResult, setUpdateResult] = useState<UpdateCheckResult | null>(null);
  const [updateBusy, setUpdateBusy] = useState<"checking" | "updating" | null>(null);
  const [updateError, setUpdateError] = useState<string | null>(null);
  const [stageWidth, setStageWidth] = useState<number>(904);
  const [systemPrefersDark, setSystemPrefersDark] = useState<boolean>(() =>
    typeof window !== "undefined"
      ? window.matchMedia("(prefers-color-scheme: dark)").matches
      : false
  );

  const remoteMenuRef = useRef<HTMLDivElement>(null);
  const audioMenuRef = useRef<HTMLDivElement>(null);
  const settingsMenuRef = useRef<HTMLDivElement>(null);
  const feedbackTimerRef = useRef<number | null>(null);
  const pulseTimersRef = useRef<Map<RemoteButton, number>>(new Map());
  const snapshotRef = useRef<AppSnapshot>(snapshot);
  snapshotRef.current = snapshot;
  const i18nRef = useRef({ t, buttonLabel, summarizeAction });
  i18nRef.current = { t, buttonLabel, summarizeAction };

  const themeMode = snapshot.config.theme_mode ?? "System";
  const isDark =
    themeMode === "Dark" || (themeMode === "System" && systemPrefersDark);

  useEffect(() => {
    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    const listener = (e: MediaQueryListEvent) => setSystemPrefersDark(e.matches);
    mq.addEventListener("change", listener);
    return () => mq.removeEventListener("change", listener);
  }, []);

  useEffect(() => {
    document.documentElement.classList.toggle("dark", isDark);
  }, [isDark]);

  // Keep native system tray menu synchronized with the active locale
  useEffect(() => {
    invoke("sync_tray_locale", { locale }).catch(() => {});
  }, [locale]);

  // Quiet startup update check
  useEffect(() => {
    const timer = window.setTimeout(() => {
      invoke<UpdateCheckResult>("check_for_updates", {
        channel: snapshotRef.current.config.update_channel ?? "Stable",
      })
        .then((res) => {
          setUpdateResult(res);
          setUpdateError(null);
        })
        .catch(() => {
          // Stay silent on background startup checks
        });
    }, 2500);
    return () => window.clearTimeout(timer);
  }, []);

  const showToast = useCallback((toast: FeedbackToast, durationMs = 1600) => {
    setFeedback(toast);
    if (feedbackTimerRef.current != null) {
      window.clearTimeout(feedbackTimerRef.current);
    }
    feedbackTimerRef.current = window.setTimeout(() => {
      setFeedback(null);
      feedbackTimerRef.current = null;
    }, durationMs);
  }, []);

  useEffect(() => {
    const unsubs: Array<() => void> = [];
    listen<RemoteStatus>("remote-status", (e) => {
      setSnapshot((prev) => (prev ? { ...prev, remote: e.payload } : prev));
    }).then((fn) => unsubs.push(fn));

    listen<VoiceStateEvent>("voice-state", (e) => {
      setVoiceState(e.payload);
    }).then((fn) => unsubs.push(fn));

    listen<VoiceMode>("voice-mode-changed", (e) => {
      setSnapshot((prev) =>
        prev ? { ...prev, config: { ...prev.config, voice_mode: e.payload } } : prev
      );
    }).then((fn) => unsubs.push(fn));

    listen<RemoteButtonEvent>("remote-button", (e) => {
      const ev = e.payload;
      setLastRawEvent(ev);
      const { t: curT, buttonLabel: curBtnLabel, summarizeAction: curSum } = i18nRef.current;

      if (ev.button) {
        const btn = ev.button;
        setPressedButtons((prev) => {
          const next = new Set(prev);
          if (ev.pressed) next.add(btn);
          else next.delete(btn);
          return next;
        });

        if (ev.pressed) {
          setPulsedButtons((prev) => {
            const next = new Set(prev);
            next.add(btn);
            return next;
          });
          const existing = pulseTimersRef.current.get(btn);
          if (existing != null) window.clearTimeout(existing);
          pulseTimersRef.current.set(
            btn,
            window.setTimeout(() => {
              setPulsedButtons((prev) => {
                const next = new Set(prev);
                next.delete(btn);
                return next;
              });
              pulseTimersRef.current.delete(btn);
            }, 280)
          );

          const mapping = snapshotRef.current.config.mappings[btn];
          const lbl = curBtnLabel(btn);
          if (ev.long_press && mapping?.long_press?.mode === "Action") {
            showToast({
              tone: "blue",
              text: `${lbl} (${curT.status.longPressTag}) → ${curSum(mapping.long_press.action)}`,
              badge: ev.intercepted ? curT.status.intercepted : undefined,
            });
          } else if (mapping && mapping.action.type !== "Passthrough") {
            showToast({
              tone: "blue",
              text: `${lbl} → ${curSum(mapping.action)}`,
              badge: ev.intercepted ? curT.status.intercepted : undefined,
            });
          } else {
            showToast({
              tone: "slate",
              text: `${lbl} · ${curT.common.defaultAction}`,
              badge: ev.intercepted ? curT.status.intercepted : undefined,
            });
          }
        }
      } else if (ev.pressed) {
        showToast({ tone: "amber", text: curT.status.unboundButton });
      }
    }).then((fn) => unsubs.push(fn));

    return () => {
      unsubs.forEach((fn) => fn());
      if (feedbackTimerRef.current != null) window.clearTimeout(feedbackTimerRef.current);
      pulseTimersRef.current.forEach((tm) => window.clearTimeout(tm));
    };
  }, [setSnapshot, showToast]);

  useEffect(() => {
    const onDocClick = (e: MouseEvent) => {
      const target = e.target as Node;
      if (
        remoteMenuRef.current?.contains(target) ||
        audioMenuRef.current?.contains(target) ||
        settingsMenuRef.current?.contains(target)
      ) {
        return;
      }
      setOpenMenu(null);
    };
    window.addEventListener("mousedown", onDocClick);
    return () => window.removeEventListener("mousedown", onDocClick);
  }, []);

  const handleRefreshAudio = useCallback(async () => {
    setRefreshingAudio(true);
    try {
      const audio = await invoke<VirtualMicStatus>("detect_audio_devices");
      setSnapshot((prev) => (prev ? { ...prev, audio } : prev));
    } finally {
      setRefreshingAudio(false);
    }
  }, [setSnapshot]);

  const handleSelectAudio = useCallback(
    async (preference: AudioPreference) => {
      const audio = await invoke<VirtualMicStatus>("select_audio_device", { preference });
      setSnapshot((prev) =>
        prev
          ? { ...prev, audio, config: { ...prev.config, audio_preference: preference } }
          : prev
      );
      setOpenMenu(null);
    },
    [setSnapshot]
  );

  const handleTestAudio = useCallback(async () => {
    await invoke("test_audio_output");
  }, []);

  const handleScanRemotes = useCallback(async () => {
    return invoke<DiscoveredRemote[]>("scan_remotes");
  }, []);

  const handleConnectRemote = useCallback(async (deviceId: string, deviceName?: string) => {
    await invoke("connect_remote", { deviceId, deviceName });
  }, []);

  const handleDisconnectRemote = useCallback(async () => {
    await invoke("disconnect_remote");
  }, []);

  const handleSelectVoiceMode = useCallback(
    async (mode: VoiceMode) => {
      await invoke("set_voice_mode", { mode });
      setSnapshot((prev) =>
        prev ? { ...prev, config: { ...prev.config, voice_mode: mode } } : prev
      );
    },
    [setSnapshot]
  );

  const handleUpdateSettings = useCallback(
    async (playVoiceCues: boolean, maxHandsfreeSecs: number) => {
      await invoke("update_settings", { playVoiceCues, maxHandsfreeSecs });
      setSnapshot((prev) =>
        prev
          ? {
              ...prev,
              config: {
                ...prev.config,
                play_voice_cues: playVoiceCues,
                max_handsfree_secs: maxHandsfreeSecs,
              },
            }
          : prev
      );
    },
    [setSnapshot]
  );

  const handleChangeTheme = useCallback(
    async (theme: ThemeMode) => {
      setSnapshot((prev) =>
        prev ? { ...prev, config: { ...prev.config, theme_mode: theme } } : prev
      );
      await invoke("set_theme_mode", { theme });
    },
    [setSnapshot]
  );

  const handleChangeLanguage = useCallback(
    async (language: LanguageMode) => {
      setSnapshot((prev) =>
        prev ? { ...prev, config: { ...prev.config, language } } : prev
      );
      await invoke("set_language", { language, resolvedLocale: locale });
    },
    [locale, setSnapshot]
  );

  const handleCheckUpdates = useCallback(
    async (channelOverride?: UpdateChannel) => {
      const channel = channelOverride ?? snapshotRef.current.config.update_channel ?? "Stable";
      setUpdateBusy("checking");
      setUpdateError(null);
      try {
        const res = await invoke<UpdateCheckResult>("check_for_updates", { channel });
        setUpdateResult(res);
      } catch (err) {
        setUpdateError(String(err));
        setUpdateResult(null);
      } finally {
        setUpdateBusy(null);
      }
    },
    []
  );

  const handleChangeUpdateChannel = useCallback(
    async (channel: UpdateChannel) => {
      setSnapshot((prev) =>
        prev ? { ...prev, config: { ...prev.config, update_channel: channel } } : prev
      );
      setUpdateResult(null);
      setUpdateError(null);
      await invoke("set_update_channel", { channel });
      void handleCheckUpdates(channel);
    },
    [handleCheckUpdates, setSnapshot]
  );

  const handleInstallUpdate = useCallback(async () => {
    if (!updateResult) return;
    setUpdateBusy("updating");
    setUpdateError(null);
    try {
      await invoke("install_update", {
        downloadUrl: updateResult.download_url ?? null,
        releaseUrl: updateResult.release_url ?? null,
        assetName: updateResult.asset_name ?? null,
      });
    } catch (err) {
      setUpdateError(String(err));
      showToast({ tone: "amber", text: String(err) }, 2400);
    } finally {
      setUpdateBusy(null);
    }
  }, [showToast, updateResult]);

  const handleToggleScreenGlow = useCallback(
    async (enabled: boolean) => {
      setSnapshot((prev) =>
        prev ? { ...prev, config: { ...prev.config, screen_glow_enabled: enabled } } : prev
      );
      await invoke("set_screen_glow_enabled", { enabled });
    },
    [setSnapshot]
  );

  const handleToggleVoiceEnhance = useCallback(
    async (enabled: boolean) => {
      setSnapshot((prev) =>
        prev ? { ...prev, config: { ...prev.config, voice_enhance: enabled } } : prev
      );
      await invoke("set_voice_enhance", { enabled });
    },
    [setSnapshot]
  );

  const handleChangeAutostart = useCallback(
    async (autoStart: boolean, silentStart: boolean) => {
      try {
        await invoke("set_autostart", { autoStart, silentStart });
        setSnapshot((prev) =>
          prev
            ? {
                ...prev,
                config: {
                  ...prev.config,
                  auto_start: autoStart,
                  silent_start: silentStart,
                },
              }
            : prev
        );
      } catch (err) {
        showToast({ tone: "amber", text: String(err) }, 2200);
      }
    },
    [setSnapshot, showToast]
  );

  const handleChangeVoiceGain = useCallback(
    async (gain: number) => {
      const clamped = Math.min(4.0, Math.max(0.5, Math.round(gain * 10) / 10));
      setSnapshot((prev) =>
        prev ? { ...prev, config: { ...prev.config, voice_gain: clamped } } : prev
      );
      await invoke("set_voice_gain", { gain: clamped });
    },
    [setSnapshot]
  );

  const handleToggleMonitor = useCallback(
    async (enabled: boolean) => {
      try {
        const active = await invoke<boolean>("set_monitor_enabled", { enabled });
        setSnapshot((prev) =>
          prev
            ? { ...prev, config: { ...prev.config, monitor_enabled: active } }
            : prev
        );
      } catch (err) {
        setSnapshot((prev) =>
          prev
            ? { ...prev, config: { ...prev.config, monitor_enabled: false } }
            : prev
        );
        showToast({ tone: "amber", text: String(err) }, 2200);
      }
    },
    [setSnapshot, showToast]
  );

  const handleChangeImeHotkey = useCallback(
    async (keys: string[] | null, mode: ImeHotkeyMode) => {
      const normalized = keys && keys.length > 0 ? keys : null;
      setSnapshot((prev) =>
        prev
          ? {
              ...prev,
              config: {
                ...prev.config,
                ime_hotkey: normalized,
                ime_hotkey_mode: mode,
              },
            }
          : prev
      );
      await invoke("set_ime_hotkey", { keys: normalized, mode });
    },
    [setSnapshot]
  );

  const handleInstallDriver = useCallback(async (): Promise<string | null> => {
    setDriverBusy("installing");
    try {
      const status = await invoke<InterceptionStatus>("install_interception_driver");
      setSnapshot((prev) => (prev ? { ...prev, interception_status: status } : prev));
      showToast(
        {
          tone: status === "Active" ? "emerald" : "amber",
          text:
            status === "Active"
              ? i18nRef.current.t.status.driverActiveToast
              : i18nRef.current.t.status.driverRebootToast,
        },
        2800
      );
      return null;
    } catch (err) {
      const msg = String(err);
      showToast({ tone: "amber", text: msg }, 2600);
      return msg;
    } finally {
      setDriverBusy(null);
    }
  }, [setSnapshot, showToast]);

  const handleUninstallDriver = useCallback(async (): Promise<string | null> => {
    setDriverBusy("uninstalling");
    try {
      const status = await invoke<InterceptionStatus>("uninstall_interception_driver");
      setSnapshot((prev) => (prev ? { ...prev, interception_status: status } : prev));
      showToast(
        {
          tone: status === "NotInstalled" ? "emerald" : "amber",
          text:
            status === "NotInstalled"
              ? i18nRef.current.t.status.driverUninstalledToast
              : i18nRef.current.t.status.driverUninstallRebootToast,
        },
        2800
      );
      return null;
    } catch (err) {
      const msg = String(err);
      showToast({ tone: "amber", text: msg }, 2600);
      return msg;
    } finally {
      setDriverBusy(null);
    }
  }, [setSnapshot, showToast]);

  const handleSaveMapping = useCallback(
    async (button: RemoteButton, mapping: ButtonMapping) => {
      await invoke("set_button_mapping", { button, mapping });
      setSnapshot((prev) =>
        prev
          ? {
              ...prev,
              config: {
                ...prev.config,
                mappings: { ...prev.config.mappings, [button]: mapping },
              },
            }
          : prev
      );
      showToast(
        {
          tone: "emerald",
          text: `${i18nRef.current.buttonLabel(button)} · ${i18nRef.current.t.common.saved}`,
        },
        1400
      );
    },
    [setSnapshot, showToast]
  );

  const handleResetMappings = useCallback(async () => {
    const mappings = await invoke<Record<RemoteButton, ButtonMapping>>("reset_mappings");
    setSnapshot((prev) =>
      prev ? { ...prev, config: { ...prev.config, mappings } } : prev
    );
    showToast({ tone: "emerald", text: i18nRef.current.t.common.resetDone }, 1400);
  }, [setSnapshot, showToast]);

  const handleFinishWizard = useCallback(async () => {
    await invoke("complete_wizard");
    setSnapshot((prev) =>
      prev ? { ...prev, config: { ...prev.config, wizard_completed: true } } : prev
    );
    setShowWizard(false);
  }, [setSnapshot]);

  const handleLearnModeChange = useCallback(async (enabled: boolean) => {
    await invoke("set_learn_mode", { enabled });
  }, []);

  const { config, audio, remote } = snapshot;
  const activeMicDevice = audio.all_output_devices.find((d) => d.id === audio.active_id);
  const highlightedButtons = new Set<RemoteButton>([
    ...pressedButtons,
    ...pulsedButtons,
  ]);
  const hasUpdateAvailable = updateResult?.status === "UpdateAvailable";

  return (
    <div className="studio-grid flex h-screen w-screen flex-col overflow-hidden">
      {/* Top Control Bar aligned edge-to-edge with the diagram callout columns */}
      <header className="z-20 flex h-14 shrink-0 items-center border-b border-slate-200/80 bg-white/85 px-6 backdrop-blur-md dark:border-slate-800/80 dark:bg-slate-900/80">
        <div
          className="mx-auto flex w-full items-center justify-between gap-3"
          style={{ maxWidth: stageWidth }}
        >
          {/* Remote Popover & Admin Pill */}
          <div className="flex items-center gap-2">
            <div className="relative" ref={remoteMenuRef}>
              <button
                type="button"
                onClick={() => setOpenMenu((m) => (m === "remote" ? null : "remote"))}
                className={[
                  "inline-flex items-center gap-2 rounded-full border px-3 py-1 text-[12px] font-medium transition cursor-pointer",
                  remote.connected
                    ? "border-emerald-200 bg-emerald-50 text-emerald-700 dark:border-emerald-800/70 dark:bg-emerald-950/60 dark:text-emerald-300"
                    : remote.connecting
                      ? "border-blue-200 bg-blue-50 text-blue-700 dark:border-blue-800/70 dark:bg-blue-950/60 dark:text-blue-300"
                      : "border-slate-200 bg-slate-50 text-slate-500 hover:bg-slate-100 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-400 dark:hover:bg-slate-700",
                ].join(" ")}
              >
                <Bluetooth className="h-3.5 w-3.5" />
                <span>
                  {remote.connected
                    ? remote.name || "G9N9N"
                    : remote.connecting
                      ? t.common.connecting
                      : t.common.disconnected}
                </span>
                {remote.connected && remote.battery != null && (
                  <span className="inline-flex items-center gap-0.5 border-l border-emerald-200 pl-1.5 tabular-nums dark:border-emerald-800/70">
                    <BatteryIcon level={remote.battery} className="h-3.5 w-3.5" />
                    {remote.battery}%
                  </span>
                )}
              </button>

              {openMenu === "remote" && (
                <RemotePopover
                  remote={remote}
                  onScan={handleScanRemotes}
                  onConnect={handleConnectRemote}
                  onDisconnect={handleDisconnectRemote}
                />
              )}
            </div>

            {snapshot.needs_admin && (
              <button
                type="button"
                onClick={() => invoke("relaunch_as_admin")}
                className="inline-flex items-center gap-1.5 rounded-full border border-amber-200 bg-amber-50 px-3 py-1 text-[12px] font-medium text-amber-700 transition hover:bg-amber-100 dark:border-amber-800/70 dark:bg-amber-950/60 dark:text-amber-300 dark:hover:bg-amber-900/60 cursor-pointer"
              >
                <Shield className="h-3.5 w-3.5" />
                <span>{t.topbar.adminPermission}</span>
              </button>
            )}
          </div>

          {/* Center: Voice Mode Toggle + Live Activity + Sidetone Toggle */}
          <div className="flex items-center gap-2.5">
            <div className="flex rounded-full border border-slate-200 bg-slate-100/90 p-0.5 dark:border-slate-700/80 dark:bg-slate-800">
              <button
                type="button"
                onClick={() => handleSelectVoiceMode("HoldToTalk")}
                className={[
                  "rounded-full px-3.5 py-1 text-[12px] font-semibold transition cursor-pointer",
                  config.voice_mode === "HoldToTalk"
                    ? "bg-white text-slate-900 shadow-sm dark:bg-slate-700 dark:text-slate-100"
                    : "text-slate-500 hover:text-slate-800 dark:text-slate-400 dark:hover:text-slate-200",
                ].join(" ")}
              >
                {t.topbar.holdToTalk}
              </button>
              <button
                type="button"
                onClick={() => handleSelectVoiceMode("HandsFreeToggle")}
                className={[
                  "rounded-full px-3.5 py-1 text-[12px] font-semibold transition cursor-pointer",
                  config.voice_mode === "HandsFreeToggle"
                    ? "bg-white text-slate-900 shadow-sm dark:bg-slate-700 dark:text-slate-100"
                    : "text-slate-500 hover:text-slate-800 dark:text-slate-400 dark:hover:text-slate-200",
                ].join(" ")}
              >
                {t.topbar.handsFree}
              </button>
            </div>

            <button
              type="button"
              onClick={() => invoke("toggle_mic_manual")}
              className={[
                "relative flex h-7 w-7 items-center justify-center rounded-full border transition cursor-pointer",
                voiceState.active
                  ? "border-blue-500 bg-blue-600 text-white"
                  : "border-slate-200 bg-white text-slate-400 hover:text-slate-700 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-400 dark:hover:text-slate-200",
              ].join(" ")}
            >
              {voiceState.active && (
                <span className="animate-pulse-ring absolute inset-0 rounded-full bg-blue-500/40" />
              )}
              <Mic className="relative h-3.5 w-3.5" />
            </button>

            <button
              type="button"
              title={t.topbar.sidetone}
              onClick={() => handleToggleMonitor(!config.monitor_enabled)}
              className={[
                "flex h-7 w-7 items-center justify-center rounded-full border transition cursor-pointer",
                config.monitor_enabled
                  ? "border-blue-500 bg-blue-600 text-white"
                  : "border-slate-200 bg-white text-slate-400 hover:text-slate-700 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-400 dark:hover:text-slate-200",
              ].join(" ")}
            >
              <Headphones className="h-3.5 w-3.5" />
            </button>
          </div>

          {/* Right: Standalone Virtual Mic Menu, Reset, Standalone Settings Popover */}
          <div className="flex items-center gap-2">
            <div className="relative" ref={audioMenuRef}>
              <button
                type="button"
                onClick={() => {
                  if (openMenu !== "audio") {
                    handleRefreshAudio();
                    setOpenMenu("audio");
                  } else {
                    setOpenMenu(null);
                  }
                }}
                className={[
                  "inline-flex items-center gap-1.5 rounded-full border px-3 py-1 text-[12px] font-medium transition cursor-pointer",
                  activeMicDevice
                    ? "border-slate-200 bg-white text-slate-700 hover:bg-slate-50 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-200 dark:hover:bg-slate-700"
                    : "border-amber-200 bg-amber-50 text-amber-700 dark:border-amber-800/70 dark:bg-amber-950/60 dark:text-amber-300",
                ].join(" ")}
              >
                <Volume2 className="h-3.5 w-3.5" />
                <span>{formatAudioDeviceLabel(activeMicDevice?.name)}</span>
              </button>

              {openMenu === "audio" && (
                <div className="absolute right-0 mt-2 w-64 overflow-hidden rounded-2xl border border-slate-200 bg-white p-1.5 shadow-xl shadow-slate-900/10 dark:border-slate-800 dark:bg-slate-900 dark:shadow-black/40">
                  {audio.steam_device ? (
                    <button
                      type="button"
                      onClick={() => handleSelectAudio("Steam")}
                      className={[
                        "flex w-full items-center justify-between rounded-xl px-3 py-2 text-left text-[12.5px] font-medium cursor-pointer",
                        audio.active_id === audio.steam_device.id
                          ? "bg-blue-50 text-blue-700 dark:bg-blue-500/15 dark:text-blue-300"
                          : "text-slate-700 hover:bg-slate-50 dark:text-slate-200 dark:hover:bg-slate-800",
                      ].join(" ")}
                    >
                      <span>Steam Streaming Mic</span>
                      {audio.active_id === audio.steam_device.id && (
                        <span className="h-1.5 w-1.5 rounded-full bg-blue-600 dark:bg-blue-400" />
                      )}
                    </button>
                  ) : (
                    <button
                      type="button"
                      onClick={() => openUrl(STEAM_URL)}
                      className="flex w-full items-center justify-between rounded-xl px-3 py-2 text-left text-[12.5px] font-medium text-slate-500 hover:bg-slate-50 dark:text-slate-400 dark:hover:bg-slate-800 cursor-pointer"
                    >
                      <span>Steam Streaming Mic</span>
                      <span className="inline-flex items-center gap-1 text-[11.5px] text-blue-600 dark:text-blue-400">
                        {t.common.install} <ExternalLink className="h-3 w-3" />
                      </span>
                    </button>
                  )}

                  {audio.vbcable_device ? (
                    <button
                      type="button"
                      onClick={() => handleSelectAudio("VbCable")}
                      className={[
                        "flex w-full items-center justify-between rounded-xl px-3 py-2 text-left text-[12.5px] font-medium cursor-pointer",
                        audio.active_id === audio.vbcable_device.id
                          ? "bg-blue-50 text-blue-700 dark:bg-blue-500/15 dark:text-blue-300"
                          : "text-slate-700 hover:bg-slate-50 dark:text-slate-200 dark:hover:bg-slate-800",
                      ].join(" ")}
                    >
                      <span>VB-CABLE</span>
                      {audio.active_id === audio.vbcable_device.id && (
                        <span className="h-1.5 w-1.5 rounded-full bg-blue-600 dark:bg-blue-400" />
                      )}
                    </button>
                  ) : (
                    <button
                      type="button"
                      onClick={() => openUrl(VBCABLE_URL)}
                      className="flex w-full items-center justify-between rounded-xl px-3 py-2 text-left text-[12.5px] font-medium text-slate-500 hover:bg-slate-50 dark:text-slate-400 dark:hover:bg-slate-800 cursor-pointer"
                    >
                      <span>VB-CABLE</span>
                      <span className="inline-flex items-center gap-1 text-[11.5px] text-blue-600 dark:text-blue-400">
                        {t.common.download} <ExternalLink className="h-3 w-3" />
                      </span>
                    </button>
                  )}

                  <div className="my-1.5 border-t border-slate-100 dark:border-slate-800" />

                  {/* Voice Gain */}
                  <div className="px-3 py-1.5">
                    <div className="mb-1.5 flex items-center justify-between text-[12px] font-medium">
                      <span className="text-slate-600 dark:text-slate-300">{t.audio.voiceGain}</span>
                      <button
                        type="button"
                        onClick={() => handleChangeVoiceGain(1.0)}
                        className="tabular-nums text-slate-500 hover:text-slate-900 dark:text-slate-400 dark:hover:text-slate-100 cursor-pointer"
                      >
                        {Math.round(config.voice_gain * 100)}%
                      </button>
                    </div>
                    <input
                      type="range"
                      min={0.5}
                      max={4.0}
                      step={0.1}
                      value={config.voice_gain}
                      onChange={(e) => handleChangeVoiceGain(parseFloat(e.target.value))}
                      className="h-1.5 w-full cursor-pointer appearance-none rounded-full bg-slate-200 accent-blue-600 dark:bg-slate-700"
                    />
                  </div>

                  {/* Sidetone & Voice Enhance inside Audio Popover */}
                  <label className="flex cursor-pointer items-center justify-between rounded-xl px-3 py-2 hover:bg-slate-50 dark:hover:bg-slate-800">
                    <span className="text-[12.5px] font-medium text-slate-700 dark:text-slate-200">
                      {t.audio.voiceEnhance}
                    </span>
                    <input
                      type="checkbox"
                      checked={config.voice_enhance}
                      onChange={(e) => handleToggleVoiceEnhance(e.target.checked)}
                      className="h-4 w-4 accent-blue-600"
                    />
                  </label>

                  <label className="flex cursor-pointer items-center justify-between rounded-xl px-3 py-2 hover:bg-slate-50 dark:hover:bg-slate-800">
                    <span className="text-[12.5px] font-medium text-slate-700 dark:text-slate-200">
                      {t.audio.sidetone}
                    </span>
                    <input
                      type="checkbox"
                      checked={config.monitor_enabled}
                      onChange={(e) => handleToggleMonitor(e.target.checked)}
                      className="h-4 w-4 accent-blue-600"
                    />
                  </label>

                  <div className="my-1 border-t border-slate-100 dark:border-slate-800" />
                  <div className="grid grid-cols-2 gap-1">
                    <button
                      type="button"
                      onClick={handleRefreshAudio}
                      className="flex items-center justify-center gap-1.5 rounded-xl py-2 text-[12px] font-medium text-slate-600 hover:bg-slate-50 dark:text-slate-300 dark:hover:bg-slate-800 cursor-pointer"
                    >
                      <RefreshCw className={`h-3.5 w-3.5 ${refreshingAudio ? "animate-spin" : ""}`} />
                      <span>{t.audio.redetect}</span>
                    </button>
                    <button
                      type="button"
                      disabled={!activeMicDevice}
                      onClick={() => {
                        handleTestAudio();
                        setOpenMenu(null);
                      }}
                      className="flex items-center justify-center gap-1.5 rounded-xl py-2 text-[12px] font-medium text-slate-600 hover:bg-slate-50 disabled:opacity-40 dark:text-slate-300 dark:hover:bg-slate-800 cursor-pointer"
                    >
                      <Volume2 className="h-3.5 w-3.5" />
                      <span>{t.audio.testTone}</span>
                    </button>
                  </div>
                </div>
              )}
            </div>

            <button
              type="button"
              title={t.topbar.resetMappings}
              onClick={handleResetMappings}
              className="flex h-8 w-8 items-center justify-center rounded-full border border-slate-200 bg-white text-slate-500 transition hover:bg-slate-50 hover:text-slate-800 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-400 dark:hover:bg-slate-700 dark:hover:text-slate-100 cursor-pointer"
            >
              <RotateCcw className="h-3.5 w-3.5" />
            </button>

            <div className="relative" ref={settingsMenuRef}>
              <button
                type="button"
                title={t.topbar.settings}
                onClick={() => setOpenMenu((m) => (m === "settings" ? null : "settings"))}
                className="relative flex h-8 w-8 items-center justify-center rounded-full border border-slate-200 bg-white text-slate-500 transition hover:bg-slate-50 hover:text-slate-800 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-400 dark:hover:bg-slate-700 dark:hover:text-slate-100 cursor-pointer"
              >
                <SlidersHorizontal className="h-3.5 w-3.5" />
                {hasUpdateAvailable && (
                  <span className="absolute -top-0.5 -right-0.5 h-2.5 w-2.5 rounded-full bg-blue-600 ring-2 ring-white dark:ring-slate-900" />
                )}
              </button>

              {openMenu === "settings" && (
                <SettingsPopover
                  themeMode={config.theme_mode}
                  language={config.language ?? "Auto"}
                  updateChannel={config.update_channel ?? "Stable"}
                  buildInfo={snapshot.build}
                  updateResult={updateResult}
                  updateBusy={updateBusy}
                  updateError={updateError}
                  imeHotkey={config.ime_hotkey}
                  imeHotkeyMode={config.ime_hotkey_mode}
                  interceptionStatus={snapshot.interception_status}
                  driverBusy={driverBusy}
                  screenGlowEnabled={config.screen_glow_enabled}
                  playVoiceCues={config.play_voice_cues}
                  autoStart={config.auto_start}
                  silentStart={config.silent_start}
                  maxHandsfreeSecs={config.max_handsfree_secs}
                  onChangeTheme={handleChangeTheme}
                  onChangeLanguage={handleChangeLanguage}
                  onChangeUpdateChannel={handleChangeUpdateChannel}
                  onCheckUpdates={() => handleCheckUpdates()}
                  onInstallUpdate={handleInstallUpdate}
                  onChangeImeHotkey={handleChangeImeHotkey}
                  onInstallDriver={handleInstallDriver}
                  onUninstallDriver={handleUninstallDriver}
                  onToggleScreenGlow={handleToggleScreenGlow}
                  onChangeAutostart={handleChangeAutostart}
                  onChange={handleUpdateSettings}
                  onReopenWizard={() => {
                    setOpenMenu(null);
                    setShowWizard(true);
                  }}
                />
              )}
            </div>
          </div>
        </div>
      </header>

      {/* Main Stage: G9N9N Remote with SVG Leader Lines */}
      <main className="relative flex-1 overflow-hidden">
        <RemoteDiagram
          mappings={config.mappings}
          selectedButton={selectedButton}
          hoveredButton={hoveredButton}
          pressedButtons={highlightedButtons}
          voiceActive={voiceState.active}
          isDark={isDark}
          imeHotkey={config.ime_hotkey}
          onSelect={(btn) => setSelectedButton(btn)}
          onHover={setHoveredButton}
          onContentWidthChange={setStageWidth}
        />

        {/* Bottom Status Pill: Voice Meter takes priority, else live button/action feedback */}
        {voiceState.active ? (
          <div className="pointer-events-none fixed bottom-4 left-1/2 flex -translate-x-1/2 items-center gap-3 rounded-full border border-blue-200 bg-white/95 px-4 py-1.5 shadow-lg shadow-blue-500/15 backdrop-blur dark:border-blue-800/70 dark:bg-slate-900/95 dark:shadow-blue-500/10">
            <span className="h-2 w-2 rounded-full bg-blue-600 dark:bg-blue-500" />
            <span className="text-[12px] font-semibold text-slate-800 dark:text-slate-100">
              {voiceState.hands_free ? t.status.handsFreeActive : t.status.listening}
            </span>
            <div className="h-1.5 w-24 overflow-hidden rounded-full bg-slate-200 dark:bg-slate-700">
              <div
                className="h-full rounded-full bg-blue-600 transition-all duration-75 dark:bg-blue-500"
                style={{ width: `${Math.round(Math.min(1, voiceState.level) * 100)}%` }}
              />
            </div>
          </div>
        ) : (
          feedback && (
            <div
              className={[
                "pointer-events-none fixed bottom-4 left-1/2 flex -translate-x-1/2 items-center gap-2 rounded-full border bg-white/95 px-4 py-1.5 text-[12px] font-medium shadow-lg backdrop-blur transition-all dark:bg-slate-900/95",
                feedback.tone === "blue"
                  ? "border-blue-200 text-slate-800 shadow-blue-500/10 dark:border-blue-800/70 dark:text-slate-100"
                  : feedback.tone === "emerald"
                    ? "border-emerald-200 text-emerald-700 shadow-emerald-500/10 dark:border-emerald-800/70 dark:text-emerald-300"
                    : feedback.tone === "amber"
                      ? "border-amber-200 text-amber-700 shadow-amber-500/10 dark:border-amber-800/70 dark:text-amber-300"
                      : "border-slate-200 text-slate-700 shadow-slate-900/10 dark:border-slate-700 dark:text-slate-200 dark:shadow-black/30",
              ].join(" ")}
            >
              <span
                className={[
                  "h-2 w-2 rounded-full",
                  feedback.tone === "blue"
                    ? "bg-blue-600 dark:bg-blue-500"
                    : feedback.tone === "emerald"
                      ? "bg-emerald-500"
                      : feedback.tone === "amber"
                        ? "bg-amber-500"
                        : "bg-slate-400 dark:bg-slate-500",
                ].join(" ")}
              />
              <span>{feedback.text}</span>
              {feedback.badge && (
                <span className="rounded-md bg-blue-50 px-1.5 py-0.5 text-[10.5px] font-semibold text-blue-700 dark:bg-blue-500/15 dark:text-blue-300">
                  {feedback.badge}
                </span>
              )}
            </div>
          )
        )}
      </main>

      {/* Side Slide-Over Mapping Editor */}
      {selectedButton && config.mappings[selectedButton] && (
        <MappingEditor
          button={selectedButton}
          mapping={config.mappings[selectedButton]}
          lastRawEvent={lastRawEvent}
          imeHotkey={config.ime_hotkey}
          imeHotkeyMode={config.ime_hotkey_mode}
          onChangeImeHotkey={handleChangeImeHotkey}
          onSave={handleSaveMapping}
          onClose={() => setSelectedButton(null)}
          onLearnModeChange={handleLearnModeChange}
        />
      )}

      {/* First-Run Onboarding Wizard */}
      {showWizard && (
        <SetupWizard
          audio={audio}
          remote={remote}
          voiceMode={config.voice_mode}
          voiceState={voiceState}
          interceptionStatus={snapshot.interception_status}
          driverBusy={driverBusy}
          onRefreshAudio={handleRefreshAudio}
          onSelectAudio={handleSelectAudio}
          onTestAudio={handleTestAudio}
          onScanRemotes={handleScanRemotes}
          onConnectRemote={handleConnectRemote}
          onSelectVoiceMode={handleSelectVoiceMode}
          onInstallDriver={handleInstallDriver}
          onUninstallDriver={handleUninstallDriver}
          onFinish={handleFinishWizard}
        />
      )}
    </div>
  );
}
