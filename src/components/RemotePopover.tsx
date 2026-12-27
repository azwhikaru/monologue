import React, { useEffect, useState } from "react";
import { Bluetooth, RefreshCw } from "lucide-react";
import type { DiscoveredRemote, RemoteStatus } from "../types";
import { useI18n } from "../i18n";
import { BatteryIcon } from "./BatteryIcon";

interface RemotePopoverProps {
  remote: RemoteStatus;
  onScan: () => Promise<DiscoveredRemote[]>;
  onConnect: (id: string, name?: string) => Promise<void>;
  onDisconnect: () => Promise<void>;
}

export const RemotePopover: React.FC<RemotePopoverProps> = ({
  remote,
  onScan,
  onConnect,
  onDisconnect,
}) => {
  const { t } = useI18n();
  const [scanning, setScanning] = useState(false);
  const [devices, setDevices] = useState<DiscoveredRemote[]>([]);

  const handleScan = async () => {
    setScanning(true);
    try {
      const list = await onScan();
      setDevices(list);
    } finally {
      setScanning(false);
    }
  };

  useEffect(() => {
    handleScan();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  return (
    <div className="absolute left-0 mt-2 w-72 overflow-hidden rounded-2xl border border-slate-200 bg-white p-2 shadow-xl shadow-slate-900/10 dark:border-slate-800 dark:bg-slate-900 dark:shadow-black/40">
      {/* Connected State Card */}
      {remote.connected && (
        <div className="mb-2 flex items-center justify-between rounded-xl border border-emerald-200/80 bg-emerald-50/70 px-3 py-2.5 dark:border-emerald-800/70 dark:bg-emerald-950/50">
          <div className="flex min-w-0 items-center gap-2.5">
            <div className="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg bg-emerald-100 text-emerald-700 dark:bg-emerald-900/70 dark:text-emerald-300">
              <Bluetooth className="h-3.5 w-3.5" />
            </div>
            <div className="min-w-0">
              <div className="truncate text-[12.5px] font-semibold text-slate-900 dark:text-slate-100">
                {remote.name || "Chromecast Remote"}
              </div>
              {remote.battery != null && (
                <div className="inline-flex items-center gap-0.5 text-[11px] font-medium text-emerald-700 dark:text-emerald-400 tabular-nums">
                  <BatteryIcon level={remote.battery} className="h-3 w-3" />
                  {remote.battery}%
                </div>
              )}
            </div>
          </div>
          <button
            type="button"
            onClick={onDisconnect}
            className="shrink-0 rounded-lg border border-emerald-200 bg-white px-2.5 py-1 text-[11.5px] font-medium text-slate-600 transition hover:bg-rose-50 hover:border-rose-200 hover:text-rose-600 dark:border-emerald-800 dark:bg-slate-900 dark:text-slate-300 dark:hover:border-rose-800 dark:hover:bg-rose-950/60 dark:hover:text-rose-400 cursor-pointer"
          >
            {t.common.disconnect}
          </button>
        </div>
      )}

      {/* Header Row */}
      <div className="flex items-center justify-between px-2 py-1">
        <span className="text-[11.5px] font-semibold text-slate-400 dark:text-slate-500">
          {t.remote.title}
        </span>
        <button
          type="button"
          onClick={handleScan}
          disabled={scanning}
          className="inline-flex items-center gap-1 rounded-lg px-2 py-1 text-[11.5px] font-medium text-slate-600 transition hover:bg-slate-100 disabled:opacity-50 dark:text-slate-300 dark:hover:bg-slate-800 cursor-pointer"
        >
          <RefreshCw className={`h-3 w-3 ${scanning ? "animate-spin" : ""}`} />
          <span>{scanning ? t.remote.scanning : t.remote.scan}</span>
        </button>
      </div>

      {/* Pairing Keycap Cue when disconnected & no devices */}
      {!remote.connected && devices.length === 0 && !scanning && (
        <div className="my-1.5 flex flex-col items-center gap-2 rounded-xl bg-slate-50 py-4 dark:bg-slate-800/60">
          <div className="flex items-center gap-2">
            <span className="inline-flex h-7 items-center rounded-full border border-slate-200 bg-white px-2.5 text-[11px] font-semibold text-slate-700 shadow-sm dark:border-slate-700 dark:bg-slate-900 dark:text-slate-200">
              {t.remote.backKey}
            </span>
            <span className="text-[12px] font-bold text-slate-300 dark:text-slate-600">+</span>
            <span className="inline-flex h-7 items-center rounded-full border border-slate-200 bg-white px-2.5 text-[11px] font-semibold text-slate-700 shadow-sm dark:border-slate-700 dark:bg-slate-900 dark:text-slate-200">
              {t.remote.homeKey}
            </span>
          </div>
          <span className="text-[11.5px] text-slate-400 dark:text-slate-500">
            {t.remote.notFound}
          </span>
        </div>
      )}

      {/* Device List */}
      {devices.length > 0 && (
        <div className="mt-1 space-y-1">
          {devices.map((dev) => {
            const isCurrent = remote.device_id === dev.id && remote.connected;
            const isConnecting = remote.device_id === dev.id && remote.connecting;
            if (isCurrent) return null;
            return (
              <div
                key={dev.id}
                className="flex items-center justify-between gap-2 rounded-xl px-2.5 py-2 hover:bg-slate-50 dark:hover:bg-slate-800/70"
              >
                <div className="min-w-0">
                  <div className="truncate text-[12.5px] font-medium text-slate-800 dark:text-slate-100">
                    {dev.name}
                  </div>
                  <div className="text-[11px] text-slate-400 dark:text-slate-500">
                    {dev.paired ? t.common.paired : t.common.unpaired}
                  </div>
                </div>
                <button
                  type="button"
                  disabled={isConnecting}
                  onClick={() => onConnect(dev.id, dev.name)}
                  className="shrink-0 rounded-lg bg-slate-900 px-2.5 py-1 text-[11.5px] font-semibold text-white transition hover:bg-slate-800 disabled:opacity-50 dark:bg-slate-100 dark:text-slate-900 dark:hover:bg-white cursor-pointer"
                >
                  {isConnecting ? t.common.connecting : t.common.connect}
                </button>
              </div>
            );
          })}
        </div>
      )}

      {remote.error && (
        <div className="mt-1.5 rounded-xl bg-rose-50 px-2.5 py-1.5 text-[11.5px] text-rose-600 dark:bg-rose-950/60 dark:text-rose-400">
          {remote.error}
        </div>
      )}
    </div>
  );
};
