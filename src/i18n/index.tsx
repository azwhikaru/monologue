import React, { createContext, useContext, useEffect, useMemo } from "react";
import type {
  LanguageMode,
  MappingAction,
  MediaAction,
  MouseAction,
  RemoteButton,
} from "../types";

export type ResolvedLocale = "zh-CN" | "zh-TW" | "en" | "ja";

export interface TranslationDict {
  common: {
    cancel: string;
    save: string;
    reset: string;
    skip: string;
    prev: string;
    next: string;
    done: string;
    install: string;
    download: string;
    uninstall: string;
    installing: string;
    uninstalling: string;
    active: string;
    pendingReboot: string;
    notInstalled: string;
    optional: string;
    connected: string;
    connecting: string;
    disconnected: string;
    disconnect: string;
    connect: string;
    paired: string;
    unpaired: string;
    defaultAction: string;
    unset: string;
    saved: string;
    resetDone: string;
  };
  topbar: {
    adminPermission: string;
    holdToTalk: string;
    handsFree: string;
    sidetone: string;
    resetMappings: string;
    settings: string;
  };
  audio: {
    notDetected: string;
    voiceGain: string;
    voiceEnhance: string;
    sidetone: string;
    redetect: string;
    testTone: string;
    priorityRecommended: string;
    ready: string;
    installSteam: string;
    downloadVbCable: string;
  };
  status: {
    handsFreeActive: string;
    listening: string;
    intercepted: string;
    unboundButton: string;
    longPressTag: string;
    driverActiveToast: string;
    driverRebootToast: string;
    driverUninstalledToast: string;
    driverUninstallRebootToast: string;
  };
  remote: {
    title: string;
    scan: string;
    scanning: string;
    rescan: string;
    notFound: string;
    backKey: string;
    homeKey: string;
  };
  settings: {
    language: string;
    languageAuto: string;
    appearance: string;
    themeSystem: string;
    themeLight: string;
    themeDark: string;
    imeHotkey: string;
    imeHold: string;
    imeTap: string;
    keyDriver: string;
    screenGlow: string;
    voiceCues: string;
    autoStart: string;
    silentStart: string;
    maxHandsFree: string;
    minuteShort: (n: number) => string;
    updates: string;
    channelStable: string;
    channelRolling: string;
    checkUpdates: string;
    checking: string;
    updateNow: string;
    updating: string;
    upToDate: string;
    updateAvailable: string;
    noRelease: string;
    checkFailed: string;
    rerunWizard: string;
  };
  hotkey: {
    clickToSet: string;
    clickToRecord: string;
    pressKey: string;
    appendKey: string;
    clear: string;
  };
  editor: {
    tabs: Record<MappingAction["type"], string>;
    argsPlaceholder: string;
    commandPlaceholder: string;
    longPress: string;
    lpOff: string;
    lpRepeat: string;
    lpAction: string;
    speed: string;
    speedSlow: string;
    speedMedium: string;
    speedFast: string;
    delay: string;
    duration: string;
    interceptOriginal: string;
    relearnButton: string;
    pressRemoteButton: string;
    buttonUpdated: string;
  };
  wizard: {
    stepAudio: string;
    stepRemote: string;
    stepVoice: string;
    stepDriver: string;
    pressVoiceToTest: string;
    capturing: string;
    downloadAndInstall: string;
    needsReboot: string;
  };
  buttons: Record<RemoteButton, string>;
  media: Record<MediaAction, string>;
  mouse: Record<MouseAction, string>;
  keys: Record<string, string>;
  actionSummary: {
    voiceInput: string;
    launchApp: string;
    openUrl: string;
    runCommand: string;
  };
}

const ZH_CN: TranslationDict = {
  common: {
    cancel: "取消",
    save: "保存",
    reset: "重置",
    skip: "跳过",
    prev: "上一步",
    next: "下一步",
    done: "开始使用",
    install: "安装",
    download: "下载",
    uninstall: "卸载",
    installing: "安装中",
    uninstalling: "卸载中",
    active: "已启用",
    pendingReboot: "需重启",
    notInstalled: "未安装",
    optional: "可选",
    connected: "已连接",
    connecting: "连接中",
    disconnected: "未连接",
    disconnect: "断开",
    connect: "连接",
    paired: "已配对",
    unpaired: "待配对",
    defaultAction: "默认",
    unset: "未设置",
    saved: "已保存",
    resetDone: "已重置",
  },
  topbar: {
    adminPermission: "管理员权限",
    holdToTalk: "按住说话",
    handsFree: "免提开关",
    sidetone: "返听",
    resetMappings: "重置映射",
    settings: "设置",
  },
  audio: {
    notDetected: "未检测到",
    voiceGain: "语音增益",
    voiceEnhance: "人声增强",
    sidetone: "返听",
    redetect: "重新检测",
    testTone: "试音",
    priorityRecommended: "优先推荐",
    ready: "已就绪",
    installSteam: "安装 Steam",
    downloadVbCable: "下载 VB-CABLE",
  },
  status: {
    handsFreeActive: "免提中",
    listening: "输入中",
    intercepted: "已拦截",
    unboundButton: "未绑定按键",
    longPressTag: "长按",
    driverActiveToast: "已启用",
    driverRebootToast: "已安装，请重启电脑",
    driverUninstalledToast: "已卸载",
    driverUninstallRebootToast: "已卸载，请重启电脑",
  },
  remote: {
    title: "遥控器",
    scan: "扫描",
    scanning: "扫描中",
    rescan: "重新扫描",
    notFound: "未发现遥控器",
    backKey: "返回",
    homeKey: "主页",
  },
  settings: {
    language: "语言",
    languageAuto: "自动",
    appearance: "外观",
    themeSystem: "自动",
    themeLight: "浅色",
    themeDark: "深色",
    imeHotkey: "输入法热键",
    imeHold: "按住同步",
    imeTap: "开关点击",
    keyDriver: "按键驱动",
    screenGlow: "屏幕光效",
    voiceCues: "语音提示音",
    autoStart: "开机自启",
    silentStart: "静默自启",
    maxHandsFree: "免提最长时长",
    minuteShort: (n) => `${n}分`,
    updates: "更新",
    channelStable: "正式版",
    channelRolling: "滚动版",
    checkUpdates: "检查更新",
    checking: "检查中",
    updateNow: "更新",
    updating: "下载中",
    upToDate: "已是最新",
    updateAvailable: "有更新",
    noRelease: "暂无发布",
    checkFailed: "检查失败",
    rerunWizard: "重新运行向导",
  },
  hotkey: {
    clickToSet: "点击设置",
    clickToRecord: "点击录制快捷键",
    pressKey: "按下按键...",
    appendKey: "追加按键",
    clear: "清除",
  },
  editor: {
    tabs: {
      Passthrough: "默认",
      KeyCombo: "快捷键",
      Media: "媒体",
      Mouse: "鼠标",
      VoiceTrigger: "语音",
      LaunchApp: "程序",
      OpenUrl: "网址",
      RunCommand: "命令",
    },
    argsPlaceholder: "参数（可选）",
    commandPlaceholder: "命令",
    longPress: "长按",
    lpOff: "关闭",
    lpRepeat: "连击",
    lpAction: "单独映射",
    speed: "速度",
    speedSlow: "慢",
    speedMedium: "中",
    speedFast: "快",
    delay: "延迟",
    duration: "时长",
    interceptOriginal: "屏蔽原键",
    relearnButton: "重新识别按键",
    pressRemoteButton: "请按下遥控器按键...",
    buttonUpdated: "已更新按键",
  },
  wizard: {
    stepAudio: "虚拟麦克风",
    stepRemote: "连接遥控器",
    stepVoice: "语音模式",
    stepDriver: "按键驱动",
    pressVoiceToTest: "按语音键试音",
    capturing: "正在拾音",
    downloadAndInstall: "下载并安装",
    needsReboot: "需重启电脑生效",
  },
  buttons: {
    Up: "方向上",
    Down: "方向下",
    Left: "方向左",
    Right: "方向右",
    Select: "确认",
    Back: "返回",
    Voice: "语音",
    Home: "主页",
    Mute: "静音",
    YouTube: "YouTube",
    Netflix: "Netflix",
    Power: "电源",
    Input: "信号源",
    VolumeUp: "音量 +",
    VolumeDown: "音量 -",
  },
  media: {
    PlayPause: "播放 / 暂停",
    NextTrack: "下一曲",
    PrevTrack: "上一曲",
    Stop: "停止",
    VolumeUp: "音量 +",
    VolumeDown: "音量 -",
    VolumeMute: "静音",
  },
  mouse: {
    LeftClick: "左键点击",
    RightClick: "右键点击",
    MiddleClick: "中键点击",
    ScrollUp: "向上滚动",
    ScrollDown: "向下滚动",
    MoveUp: "光标上移",
    MoveDown: "光标下移",
    MoveLeft: "光标左移",
    MoveRight: "光标右移",
  },
  keys: {
    LCtrl: "左 Ctrl",
    RCtrl: "右 Ctrl",
    LShift: "左 Shift",
    RShift: "右 Shift",
    LAlt: "左 Alt",
    RAlt: "右 Alt",
    LWin: "左 Win",
    RWin: "右 Win",
    ArrowUp: "↑",
    ArrowDown: "↓",
    ArrowLeft: "←",
    ArrowRight: "→",
    Escape: "Esc",
    Backquote: "`",
    PrintScreen: "PrtSc",
  },
  actionSummary: {
    voiceInput: "语音输入",
    launchApp: "启动程序",
    openUrl: "打开网址",
    runCommand: "执行命令",
  },
};

const ZH_TW: TranslationDict = {
  common: {
    cancel: "取消",
    save: "儲存",
    reset: "重設",
    skip: "略過",
    prev: "上一步",
    next: "下一步",
    done: "開始使用",
    install: "安裝",
    download: "下載",
    uninstall: "解除安裝",
    installing: "安裝中",
    uninstalling: "解除安裝中",
    active: "已啟用",
    pendingReboot: "需重新啟動",
    notInstalled: "未安裝",
    optional: "選用",
    connected: "已連線",
    connecting: "連線中",
    disconnected: "未連線",
    disconnect: "中斷連線",
    connect: "連線",
    paired: "已配對",
    unpaired: "待配對",
    defaultAction: "預設",
    unset: "未設定",
    saved: "已儲存",
    resetDone: "已重設",
  },
  topbar: {
    adminPermission: "系統管理員權限",
    holdToTalk: "按住說話",
    handsFree: "免持開關",
    sidetone: "返聽",
    resetMappings: "重設對應",
    settings: "設定",
  },
  audio: {
    notDetected: "未偵測到",
    voiceGain: "語音增益",
    voiceEnhance: "人聲增強",
    sidetone: "返聽",
    redetect: "重新偵測",
    testTone: "試音",
    priorityRecommended: "優先推薦",
    ready: "已就緒",
    installSteam: "安裝 Steam",
    downloadVbCable: "下載 VB-CABLE",
  },
  status: {
    handsFreeActive: "免持中",
    listening: "輸入中",
    intercepted: "已攔截",
    unboundButton: "未綁定按鍵",
    longPressTag: "長按",
    driverActiveToast: "已啟用",
    driverRebootToast: "已安裝，請重新啟動電腦",
    driverUninstalledToast: "已解除安裝",
    driverUninstallRebootToast: "已解除安裝，請重新啟動電腦",
  },
  remote: {
    title: "遙控器",
    scan: "掃描",
    scanning: "掃描中",
    rescan: "重新掃描",
    notFound: "找不到遙控器",
    backKey: "返回",
    homeKey: "首頁",
  },
  settings: {
    language: "語言",
    languageAuto: "自動",
    appearance: "外觀",
    themeSystem: "自動",
    themeLight: "淺色",
    themeDark: "深色",
    imeHotkey: "輸入法快速鍵",
    imeHold: "按住同步",
    imeTap: "開關點擊",
    keyDriver: "按鍵驅動",
    screenGlow: "螢幕光效",
    voiceCues: "語音提示音",
    autoStart: "開機自動啟動",
    silentStart: "靜默啟動",
    maxHandsFree: "免持最長時長",
    minuteShort: (n) => `${n}分`,
    updates: "更新",
    channelStable: "正式版",
    channelRolling: "滾動版",
    checkUpdates: "檢查更新",
    checking: "檢查中",
    updateNow: "更新",
    updating: "下載中",
    upToDate: "已是最新",
    updateAvailable: "有更新",
    noRelease: "暫無發佈",
    checkFailed: "檢查失敗",
    rerunWizard: "重新執行精靈",
  },
  hotkey: {
    clickToSet: "點擊設定",
    clickToRecord: "點擊錄製快速鍵",
    pressKey: "按下按鍵...",
    appendKey: "附加按鍵",
    clear: "清除",
  },
  editor: {
    tabs: {
      Passthrough: "預設",
      KeyCombo: "快速鍵",
      Media: "媒體",
      Mouse: "滑鼠",
      VoiceTrigger: "語音",
      LaunchApp: "程式",
      OpenUrl: "網址",
      RunCommand: "指令",
    },
    argsPlaceholder: "參數（選填）",
    commandPlaceholder: "指令",
    longPress: "長按",
    lpOff: "關閉",
    lpRepeat: "連發",
    lpAction: "獨立對應",
    speed: "速度",
    speedSlow: "慢",
    speedMedium: "中",
    speedFast: "快",
    delay: "延遲",
    duration: "時長",
    interceptOriginal: "封鎖原鍵",
    relearnButton: "重新識別按鍵",
    pressRemoteButton: "請按下遙控器按鍵...",
    buttonUpdated: "已更新按鍵",
  },
  wizard: {
    stepAudio: "虛擬麥克風",
    stepRemote: "連線遙控器",
    stepVoice: "語音模式",
    stepDriver: "按鍵驅動",
    pressVoiceToTest: "按語音鍵試音",
    capturing: "正在收音",
    downloadAndInstall: "下載並安裝",
    needsReboot: "需重新啟動電腦生效",
  },
  buttons: {
    Up: "方向上",
    Down: "方向下",
    Left: "方向左",
    Right: "方向右",
    Select: "確認",
    Back: "返回",
    Voice: "語音",
    Home: "首頁",
    Mute: "靜音",
    YouTube: "YouTube",
    Netflix: "Netflix",
    Power: "電源",
    Input: "訊號源",
    VolumeUp: "音量 +",
    VolumeDown: "音量 -",
  },
  media: {
    PlayPause: "播放 / 暫停",
    NextTrack: "下一首",
    PrevTrack: "上一首",
    Stop: "停止",
    VolumeUp: "音量 +",
    VolumeDown: "音量 -",
    VolumeMute: "靜音",
  },
  mouse: {
    LeftClick: "左鍵點擊",
    RightClick: "右鍵點擊",
    MiddleClick: "中鍵點擊",
    ScrollUp: "向上捲動",
    ScrollDown: "向下捲動",
    MoveUp: "游標上移",
    MoveDown: "游標下移",
    MoveLeft: "游標左移",
    MoveRight: "游標右移",
  },
  keys: {
    LCtrl: "左 Ctrl",
    RCtrl: "右 Ctrl",
    LShift: "左 Shift",
    RShift: "右 Shift",
    LAlt: "左 Alt",
    RAlt: "右 Alt",
    LWin: "左 Win",
    RWin: "右 Win",
    ArrowUp: "↑",
    ArrowDown: "↓",
    ArrowLeft: "←",
    ArrowRight: "→",
    Escape: "Esc",
    Backquote: "`",
    PrintScreen: "PrtSc",
  },
  actionSummary: {
    voiceInput: "語音輸入",
    launchApp: "啟動程式",
    openUrl: "開啟網址",
    runCommand: "執行指令",
  },
};

const EN: TranslationDict = {
  common: {
    cancel: "Cancel",
    save: "Save",
    reset: "Reset",
    skip: "Skip",
    prev: "Back",
    next: "Next",
    done: "Done",
    install: "Install",
    download: "Download",
    uninstall: "Uninstall",
    installing: "Installing",
    uninstalling: "Removing",
    active: "Active",
    pendingReboot: "Reboot",
    notInstalled: "Not Installed",
    optional: "Optional",
    connected: "Connected",
    connecting: "Connecting",
    disconnected: "Disconnected",
    disconnect: "Disconnect",
    connect: "Connect",
    paired: "Paired",
    unpaired: "Unpaired",
    defaultAction: "Default",
    unset: "Unset",
    saved: "Saved",
    resetDone: "Reset",
  },
  topbar: {
    adminPermission: "Admin",
    holdToTalk: "Hold",
    handsFree: "Hands-free",
    sidetone: "Monitor",
    resetMappings: "Reset mappings",
    settings: "Settings",
  },
  audio: {
    notDetected: "No device",
    voiceGain: "Voice Gain",
    voiceEnhance: "Voice Enhance",
    sidetone: "Monitor",
    redetect: "Refresh",
    testTone: "Test",
    priorityRecommended: "Recommended",
    ready: "Ready",
    installSteam: "Install Steam",
    downloadVbCable: "Download VB-CABLE",
  },
  status: {
    handsFreeActive: "Hands-free",
    listening: "Listening",
    intercepted: "Blocked",
    unboundButton: "Unbound key",
    longPressTag: "Hold",
    driverActiveToast: "Active",
    driverRebootToast: "Installed. Restart PC.",
    driverUninstalledToast: "Uninstalled",
    driverUninstallRebootToast: "Removed. Restart PC.",
  },
  remote: {
    title: "Remotes",
    scan: "Scan",
    scanning: "Scanning",
    rescan: "Rescan",
    notFound: "No remote found",
    backKey: "Back",
    homeKey: "Home",
  },
  settings: {
    language: "Language",
    languageAuto: "Auto",
    appearance: "Theme",
    themeSystem: "Auto",
    themeLight: "Light",
    themeDark: "Dark",
    imeHotkey: "Voice Hotkey",
    imeHold: "Hold Sync",
    imeTap: "Toggle Tap",
    keyDriver: "Key Driver",
    screenGlow: "Edge Glow",
    voiceCues: "Voice Chimes",
    autoStart: "Launch at Login",
    silentStart: "Start Hidden",
    maxHandsFree: "Hands-free Limit",
    minuteShort: (n) => `${n}m`,
    updates: "Updates",
    channelStable: "Stable",
    channelRolling: "Rolling",
    checkUpdates: "Check",
    checking: "Checking",
    updateNow: "Update",
    updating: "Downloading",
    upToDate: "Up to date",
    updateAvailable: "Available",
    noRelease: "No release",
    checkFailed: "Failed",
    rerunWizard: "Setup Wizard",
  },
  hotkey: {
    clickToSet: "Click to set",
    clickToRecord: "Record shortcut",
    pressKey: "Press key...",
    appendKey: "Add key",
    clear: "Clear",
  },
  editor: {
    tabs: {
      Passthrough: "Default",
      KeyCombo: "Shortcut",
      Media: "Media",
      Mouse: "Mouse",
      VoiceTrigger: "Voice",
      LaunchApp: "App",
      OpenUrl: "URL",
      RunCommand: "Command",
    },
    argsPlaceholder: "Args (optional)",
    commandPlaceholder: "Command",
    longPress: "Long Press",
    lpOff: "Off",
    lpRepeat: "Repeat",
    lpAction: "Action",
    speed: "Speed",
    speedSlow: "Slow",
    speedMedium: "Med",
    speedFast: "Fast",
    delay: "Delay",
    duration: "Hold",
    interceptOriginal: "Block original",
    relearnButton: "Re-learn key",
    pressRemoteButton: "Press remote key...",
    buttonUpdated: "Key updated",
  },
  wizard: {
    stepAudio: "Virtual Mic",
    stepRemote: "Connect Remote",
    stepVoice: "Voice Mode",
    stepDriver: "Key Driver",
    pressVoiceToTest: "Press Voice to test",
    capturing: "Listening",
    downloadAndInstall: "Install",
    needsReboot: "Restart required",
  },
  buttons: {
    Up: "Up",
    Down: "Down",
    Left: "Left",
    Right: "Right",
    Select: "Select",
    Back: "Back",
    Voice: "Voice",
    Home: "Home",
    Mute: "Mute",
    YouTube: "YouTube",
    Netflix: "Netflix",
    Power: "Power",
    Input: "Input",
    VolumeUp: "Volume +",
    VolumeDown: "Volume -",
  },
  media: {
    PlayPause: "Play / Pause",
    NextTrack: "Next Track",
    PrevTrack: "Prev Track",
    Stop: "Stop",
    VolumeUp: "Volume +",
    VolumeDown: "Volume -",
    VolumeMute: "Mute",
  },
  mouse: {
    LeftClick: "Left Click",
    RightClick: "Right Click",
    MiddleClick: "Middle Click",
    ScrollUp: "Scroll Up",
    ScrollDown: "Scroll Down",
    MoveUp: "Cursor Up",
    MoveDown: "Cursor Down",
    MoveLeft: "Cursor Left",
    MoveRight: "Cursor Right",
  },
  keys: {
    LCtrl: "LCtrl",
    RCtrl: "RCtrl",
    LShift: "LShift",
    RShift: "RShift",
    LAlt: "LAlt",
    RAlt: "RAlt",
    LWin: "LWin",
    RWin: "RWin",
    ArrowUp: "↑",
    ArrowDown: "↓",
    ArrowLeft: "←",
    ArrowRight: "→",
    Escape: "Esc",
    Backquote: "`",
    PrintScreen: "PrtSc",
  },
  actionSummary: {
    voiceInput: "Voice",
    launchApp: "App",
    openUrl: "URL",
    runCommand: "Command",
  },
};

const JA: TranslationDict = {
  common: {
    cancel: "キャンセル",
    save: "保存",
    reset: "リセット",
    skip: "スキップ",
    prev: "戻る",
    next: "次へ",
    done: "完了",
    install: "インストール",
    download: "ダウンロード",
    uninstall: "アンインストール",
    installing: "導入中",
    uninstalling: "削除中",
    active: "有効",
    pendingReboot: "要再起動",
    notInstalled: "未導入",
    optional: "任意",
    connected: "接続済み",
    connecting: "接続中",
    disconnected: "未接続",
    disconnect: "切断",
    connect: "接続",
    paired: "ペア済み",
    unpaired: "未ペア",
    defaultAction: "既定",
    unset: "未設定",
    saved: "保存しました",
    resetDone: "リセット完了",
  },
  topbar: {
    adminPermission: "管理者権限",
    holdToTalk: "押して話す",
    handsFree: "ハンズフリー",
    sidetone: "モニター",
    resetMappings: "割り当てをリセット",
    settings: "設定",
  },
  audio: {
    notDetected: "未検出",
    voiceGain: "音声ゲイン",
    voiceEnhance: "音声補正",
    sidetone: "モニター",
    redetect: "再検出",
    testTone: "テスト",
    priorityRecommended: "推奨",
    ready: "準備完了",
    installSteam: "Steam を導入",
    downloadVbCable: "VB-CABLE を入手",
  },
  status: {
    handsFreeActive: "ハンズフリー中",
    listening: "入力中",
    intercepted: "ブロック",
    unboundButton: "未登録ボタン",
    longPressTag: "長押し",
    driverActiveToast: "有効になりました",
    driverRebootToast: "導入完了・PC を再起動してください",
    driverUninstalledToast: "削除しました",
    driverUninstallRebootToast: "削除完了・PC を再起動してください",
  },
  remote: {
    title: "リモコン",
    scan: "スキャン",
    scanning: "検索中",
    rescan: "再スキャン",
    notFound: "リモコンが見つかりません",
    backKey: "戻る",
    homeKey: "ホーム",
  },
  settings: {
    language: "言語",
    languageAuto: "自動",
    appearance: "外観",
    themeSystem: "自動",
    themeLight: "ライト",
    themeDark: "ダーク",
    imeHotkey: "音声入力キー",
    imeHold: "長押し同期",
    imeTap: "切替タップ",
    keyDriver: "キードライバー",
    screenGlow: "エッジ発光",
    voiceCues: "効果音",
    autoStart: "自動起動",
    silentStart: "サイレント起動",
    maxHandsFree: "連続通話上限",
    minuteShort: (n) => `${n}分`,
    updates: "更新",
    channelStable: "正式版",
    channelRolling: "ローリング",
    checkUpdates: "更新を確認",
    checking: "確認中",
    updateNow: "更新",
    updating: "取得中",
    upToDate: "最新です",
    updateAvailable: "更新あり",
    noRelease: "リリースなし",
    checkFailed: "確認失敗",
    rerunWizard: "セットアップを再実行",
  },
  hotkey: {
    clickToSet: "クリックして設定",
    clickToRecord: "ショートカットを録音",
    pressKey: "キーを押してください...",
    appendKey: "キーを追加",
    clear: "クリア",
  },
  editor: {
    tabs: {
      Passthrough: "既定",
      KeyCombo: "キー",
      Media: "メディア",
      Mouse: "マウス",
      VoiceTrigger: "音声",
      LaunchApp: "アプリ",
      OpenUrl: "URL",
      RunCommand: "コマンド",
    },
    argsPlaceholder: "引数（任意）",
    commandPlaceholder: "コマンド",
    longPress: "長押し",
    lpOff: "オフ",
    lpRepeat: "連打",
    lpAction: "個別設定",
    speed: "速度",
    speedSlow: "遅",
    speedMedium: "中",
    speedFast: "速",
    delay: "遅延",
    duration: "時間",
    interceptOriginal: "元キーを無効化",
    relearnButton: "ボタンを再認識",
    pressRemoteButton: "リモコンのボタンを押してください...",
    buttonUpdated: "ボタンを更新しました",
  },
  wizard: {
    stepAudio: "仮想マイク",
    stepRemote: "リモコン接続",
    stepVoice: "音声モード",
    stepDriver: "キードライバー",
    pressVoiceToTest: "音声ボタンでテスト",
    capturing: "収音中",
    downloadAndInstall: "ダウンロードして導入",
    needsReboot: "反映には再起動が必要です",
  },
  buttons: {
    Up: "上",
    Down: "下",
    Left: "左",
    Right: "右",
    Select: "決定",
    Back: "戻る",
    Voice: "音声",
    Home: "ホーム",
    Mute: "ミュート",
    YouTube: "YouTube",
    Netflix: "Netflix",
    Power: "電源",
    Input: "入力切替",
    VolumeUp: "音量 +",
    VolumeDown: "音量 -",
  },
  media: {
    PlayPause: "再生 / 一時停止",
    NextTrack: "次の曲",
    PrevTrack: "前の曲",
    Stop: "停止",
    VolumeUp: "音量 +",
    VolumeDown: "音量 -",
    VolumeMute: "ミュート",
  },
  mouse: {
    LeftClick: "左クリック",
    RightClick: "右クリック",
    MiddleClick: "中クリック",
    ScrollUp: "上スクロール",
    ScrollDown: "下スクロール",
    MoveUp: "カーソル上",
    MoveDown: "カーソル下",
    MoveLeft: "カーソル左",
    MoveRight: "カーソル右",
  },
  keys: {
    LCtrl: "左 Ctrl",
    RCtrl: "右 Ctrl",
    LShift: "左 Shift",
    RShift: "右 Shift",
    LAlt: "左 Alt",
    RAlt: "右 Alt",
    LWin: "左 Win",
    RWin: "右 Win",
    ArrowUp: "↑",
    ArrowDown: "↓",
    ArrowLeft: "←",
    ArrowRight: "→",
    Escape: "Esc",
    Backquote: "`",
    PrintScreen: "PrtSc",
  },
  actionSummary: {
    voiceInput: "音声入力",
    launchApp: "アプリ起動",
    openUrl: "URL を開く",
    runCommand: "コマンド",
  },
};

const DICTS: Record<ResolvedLocale, TranslationDict> = {
  "zh-CN": ZH_CN,
  "zh-TW": ZH_TW,
  en: EN,
  ja: JA,
};

export function resolveLocale(mode: LanguageMode): ResolvedLocale {
  if (mode === "ZhCn") return "zh-CN";
  if (mode === "ZhTw") return "zh-TW";
  if (mode === "En") return "en";
  if (mode === "Ja") return "ja";

  const candidates =
    typeof navigator !== "undefined"
      ? navigator.languages && navigator.languages.length > 0
        ? navigator.languages
        : [navigator.language]
      : ["en"];

  for (const raw of candidates) {
    const lang = (raw || "").toLowerCase();
    if (lang.startsWith("zh")) {
      if (
        lang.includes("tw") ||
        lang.includes("hk") ||
        lang.includes("mo") ||
        lang.includes("hant")
      ) {
        return "zh-TW";
      }
      return "zh-CN";
    }
    if (lang.startsWith("ja")) return "ja";
    if (lang.startsWith("en")) return "en";
  }
  return "en";
}

interface I18nContextValue {
  locale: ResolvedLocale;
  t: TranslationDict;
  buttonLabel: (btn: RemoteButton) => string;
  mediaLabel: (kind: MediaAction) => string;
  mouseLabel: (kind: MouseAction) => string;
  formatHotkey: (keys?: string[] | null) => string;
  summarizeAction: (action: MappingAction) => string;
  formatAudioDeviceLabel: (name?: string | null) => string;
}

const I18nContext = createContext<I18nContextValue | null>(null);

export const I18nProvider: React.FC<{
  mode: LanguageMode;
  children: React.ReactNode;
}> = ({ mode, children }) => {
  const locale = useMemo(() => resolveLocale(mode), [mode]);

  useEffect(() => {
    document.documentElement.lang = locale;
  }, [locale]);

  const value = useMemo<I18nContextValue>(() => {
    const t = DICTS[locale];
    const formatHotkey = (keys?: string[] | null) => {
      if (!keys || keys.length === 0) return "";
      return keys.map((k) => t.keys[k] ?? k).join(" + ");
    };
    const summarizeAction = (action: MappingAction) => {
      switch (action.type) {
        case "Passthrough":
          return t.common.defaultAction;
        case "VoiceTrigger":
          return action.combo_hotkey && action.combo_hotkey.length > 0
            ? `${t.editor.tabs.VoiceTrigger} + ${formatHotkey(action.combo_hotkey)}`
            : t.actionSummary.voiceInput;
        case "KeyCombo":
          return action.keys.length > 0 ? formatHotkey(action.keys) : t.common.unset;
        case "Media":
          return t.media[action.kind];
        case "Mouse":
          return t.mouse[action.kind];
        case "LaunchApp": {
          if (!action.path) return t.actionSummary.launchApp;
          const parts = action.path.split(/[\\/]/);
          return parts[parts.length - 1] || action.path;
        }
        case "OpenUrl":
          try {
            return new URL(action.url).hostname || t.actionSummary.openUrl;
          } catch {
            return action.url || t.actionSummary.openUrl;
          }
        case "RunCommand":
          return action.command ? action.command.slice(0, 16) : t.actionSummary.runCommand;
      }
    };
    const formatAudioDeviceLabel = (name?: string | null) => {
      if (!name) return t.audio.notDetected;
      const lower = name.toLowerCase();
      if (lower.includes("steam streaming microphone")) {
        return "Steam Streaming Mic";
      }
      if (lower.includes("cable input") || lower.includes("vb-audio")) {
        return "VB-CABLE";
      }
      return name.length > 26 ? name.slice(0, 24) + "…" : name;
    };
    return {
      locale,
      t,
      buttonLabel: (btn) => t.buttons[btn],
      mediaLabel: (kind) => t.media[kind],
      mouseLabel: (kind) => t.mouse[kind],
      formatHotkey,
      summarizeAction,
      formatAudioDeviceLabel,
    };
  }, [locale]);

  return <I18nContext.Provider value={value}>{children}</I18nContext.Provider>;
};

export function useI18n(): I18nContextValue {
  const ctx = useContext(I18nContext);
  if (!ctx) {
    throw new Error("useI18n must be used within I18nProvider");
  }
  return ctx;
}
