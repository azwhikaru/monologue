import React, { useEffect, useRef } from "react";
import { Repeat2 } from "lucide-react";
import remoteImg from "../assets/g9n9n-remote.png";
import type { ButtonMapping, RemoteButton } from "../types";
import { useI18n } from "../i18n";

interface RemoteDiagramProps {
  mappings: Record<RemoteButton, ButtonMapping>;
  selectedButton: RemoteButton | null;
  hoveredButton: RemoteButton | null;
  pressedButtons: Set<RemoteButton>;
  voiceActive: boolean;
  isDark: boolean;
  imeHotkey?: string[] | null;
  onSelect: (button: RemoteButton) => void;
  onHover: (button: RemoteButton | null) => void;
  onContentWidthChange?: (width: number) => void;
}

// Cropped transparent G9N9N studio image: 341 x 1010
const SRC_W = 341;
const SRC_H = 1010;
const IMG_W = 182;
const SCALE = IMG_W / SRC_W;
const IMG_H = +(SRC_H * SCALE).toFixed(2);
const IMG_X = +(500 - IMG_W / 2).toFixed(2);
const IMG_Y = 12;

// Uniform pixel-space coordinate helpers (zero aspect drift)
const px = (x: number) => +(IMG_X + x * SCALE).toFixed(1);
const py = (y: number) => +(IMG_Y + y * SCALE).toFixed(1);
const pr = (r: number) => +(r * SCALE).toFixed(1);

function describeRingSector(
  cx: number,
  cy: number,
  rInner: number,
  rOuter: number,
  startDeg: number,
  endDeg: number
): string {
  const rad = (deg: number) => (deg * Math.PI) / 180;
  const pt = (r: number, deg: number) => ({
    x: +(cx + r * Math.cos(rad(deg))).toFixed(1),
    y: +(cy + r * Math.sin(rad(deg))).toFixed(1),
  });
  const o1 = pt(rOuter, startDeg);
  const o2 = pt(rOuter, endDeg);
  const i2 = pt(rInner, endDeg);
  const i1 = pt(rInner, startDeg);
  const largeArc = endDeg - startDeg > 180 ? 1 : 0;
  return [
    `M ${o1.x} ${o1.y}`,
    `A ${rOuter} ${rOuter} 0 ${largeArc} 1 ${o2.x} ${o2.y}`,
    `L ${i2.x} ${i2.y}`,
    `A ${rInner} ${rInner} 0 ${largeArc} 0 ${i1.x} ${i1.y}`,
    "Z",
  ].join(" ");
}

const DPAD_CX = px(167.5);
const DPAD_CY = py(165.5);
const DPAD_RIN = pr(55.5);
const DPAD_ROUT = pr(138.5);

type HitZone =
  | { button: RemoteButton; kind: "path"; d: string }
  | { button: RemoteButton; kind: "circle"; cx: number; cy: number; r: number }
  | { button: RemoteButton; kind: "rect"; x: number; y: number; w: number; h: number; rx: number };

// Pixel-measured hit zones directly over g9n9n-remote.png (341 x 1010)
const HIT_ZONES: HitZone[] = [
  // D-Pad annular ring sectors with 2.5° separation gaps
  {
    button: "Up",
    kind: "path",
    d: describeRingSector(DPAD_CX, DPAD_CY, DPAD_RIN, DPAD_ROUT, -132.5, -47.5),
  },
  {
    button: "Right",
    kind: "path",
    d: describeRingSector(DPAD_CX, DPAD_CY, DPAD_RIN, DPAD_ROUT, -42.5, 42.5),
  },
  {
    button: "Down",
    kind: "path",
    d: describeRingSector(DPAD_CX, DPAD_CY, DPAD_RIN, DPAD_ROUT, 47.5, 132.5),
  },
  {
    button: "Left",
    kind: "path",
    d: describeRingSector(DPAD_CX, DPAD_CY, DPAD_RIN, DPAD_ROUT, 137.5, 222.5),
  },
  // Center Select
  { button: "Select", kind: "circle", cx: px(167.5), cy: py(165.5), r: pr(53.5) },

  // Right-edge Volume Rocker
  {
    button: "VolumeUp",
    kind: "rect",
    x: px(326.5),
    y: py(205),
    w: pr(8.5),
    h: +(py(281) - py(205)).toFixed(1),
    rx: 3,
  },
  {
    button: "VolumeDown",
    kind: "rect",
    x: px(326.5),
    y: py(285),
    w: pr(8.5),
    h: +(py(361) - py(285)).toFixed(1),
    rx: 3,
  },

  // Row 1: Back & Voice
  { button: "Back", kind: "circle", cx: px(90.0), cy: py(377.0), r: pr(50.0) },
  { button: "Voice", kind: "circle", cx: px(245.0), cy: py(377.5), r: pr(50.5) },

  // Row 2: Home & Mute
  { button: "Home", kind: "circle", cx: px(90.0), cy: py(507.0), r: pr(50.0) },
  { button: "Mute", kind: "circle", cx: px(245.0), cy: py(507.0), r: pr(50.0) },

  // Row 3: YouTube & Netflix
  { button: "YouTube", kind: "circle", cx: px(90.0), cy: py(636.0), r: pr(50.0) },
  { button: "Netflix", kind: "circle", cx: px(245.0), cy: py(636.0), r: pr(50.0) },

  // Row 4: Power & Input
  { button: "Power", kind: "circle", cx: px(89.5), cy: py(757.5), r: pr(27.5) },
  { button: "Input", kind: "circle", cx: px(245.5), cy: py(757.5), r: pr(27.5) },
];

interface CalloutDef {
  button: RemoteButton;
  side: "left" | "right";
  ax: number;
  ay: number;
  cy: number;
  customPath?: string;
}

const LEFT_CARD_END_X = 286;
const RIGHT_CARD_START_X = 714;
const CARD_WIDTH = 224;
const CARD_HEIGHT = 40;

const SELECT_AX = px(205.3);
const SELECT_AY = py(127.7);
const SELECT_CY = py(67);

// Symmetrical, physically aligned callouts anchored cleanly to outer button rims
const CALLOUTS: CalloutDef[] = [
  // Left column: 7 pure horizontal lines aligned straight to each button
  { button: "Up", side: "left", ax: px(69.5), ay: py(67), cy: py(67) },
  { button: "Left", side: "left", ax: px(26.5), ay: py(165.5), cy: py(165.5) },
  { button: "Down", side: "left", ax: px(69.5), ay: py(264), cy: py(264) },
  { button: "Back", side: "left", ax: px(38), ay: py(377), cy: py(377) },
  { button: "Home", side: "left", ax: px(38), ay: py(507), cy: py(507) },
  { button: "YouTube", side: "left", ax: px(38), ay: py(636), cy: py(636) },
  { button: "Power", side: "left", ax: px(60), ay: py(757.5), cy: py(757.5) },

  // Right column: mirrored Y positions + silky Bezier curves only where needed
  {
    button: "Select",
    side: "right",
    ax: SELECT_AX,
    ay: SELECT_AY,
    cy: SELECT_CY,
    customPath: `M ${RIGHT_CARD_START_X} ${SELECT_CY} L ${px(344)} ${SELECT_CY} C ${px(280)} ${SELECT_CY}, ${px(250)} ${SELECT_AY}, ${SELECT_AX} ${SELECT_AY}`,
  },
  { button: "Right", side: "right", ax: px(308.5), ay: py(165.5), cy: py(165.5) },
  { button: "VolumeUp", side: "right", ax: px(337), ay: py(243), cy: 147 },
  { button: "VolumeDown", side: "right", ax: px(337), ay: py(323), cy: 192 },
  { button: "Voice", side: "right", ax: px(297.5), ay: py(377.5), cy: 237 },
  { button: "Mute", side: "right", ax: px(297), ay: py(507), cy: py(507) },
  { button: "Netflix", side: "right", ax: px(297), ay: py(636), cy: py(636) },
  { button: "Input", side: "right", ax: px(275), ay: py(757.5), cy: py(757.5) },
];

function buildLeaderPath(c: CalloutDef): string {
  if (c.customPath) return c.customPath;
  const cardEdgeX = c.side === "left" ? LEFT_CARD_END_X : RIGHT_CARD_START_X;
  if (Math.abs(c.cy - c.ay) < 1.5) {
    return `M ${cardEdgeX} ${c.ay} L ${c.ax} ${c.ay}`;
  }
  const dx = c.ax - cardEdgeX;
  const cp1x = +(cardEdgeX + dx * 0.45).toFixed(1);
  const cp2x = +(cardEdgeX + dx * 0.55).toFixed(1);
  return `M ${cardEdgeX} ${c.cy} C ${cp1x} ${c.cy}, ${cp2x} ${c.ay}, ${c.ax} ${c.ay}`;
}

export const RemoteDiagram: React.FC<RemoteDiagramProps> = ({
  mappings,
  selectedButton,
  hoveredButton,
  pressedButtons,
  voiceActive,
  isDark,
  imeHotkey,
  onSelect,
  onHover,
  onContentWidthChange,
}) => {
  const { t, buttonLabel, formatHotkey, summarizeAction } = useI18n();
  const svgRef = useRef<SVGSVGElement>(null);

  useEffect(() => {
    const svg = svgRef.current;
    if (!svg || !onContentWidthChange) return;
    const measure = () => {
      const rect = svg.getBoundingClientRect();
      const width = Math.round(Math.min(rect.width, rect.height * (876 / 565)));
      if (width > 0) onContentWidthChange(width);
    };
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(svg);
    return () => ro.disconnect();
  }, [onContentWidthChange]);

  const isActive = (btn: RemoteButton) =>
    selectedButton === btn ||
    hoveredButton === btn ||
    pressedButtons.has(btn) ||
    (btn === "Voice" && voiceActive);

  const isPressed = (btn: RemoteButton) =>
    pressedButtons.has(btn) || (btn === "Voice" && voiceActive);

  const idleLineStroke = isDark ? "#334155" : "#CBD5E1";
  const activeLineStroke = isDark ? "#E2E8F0" : "#0F172A";
  const pressedBlue = isDark ? "#3B82F6" : "#2563EB";
  const idleDotFill = isDark ? "#475569" : "#94A3B8";
  const anchorIdleFill = "#64748B";
  const anchorStroke = isDark ? "#0F172A" : "#FFFFFF";

  return (
    <div className="mx-auto flex h-full w-full items-center justify-center px-6 pt-2 pb-12">
      <svg
        ref={svgRef}
        viewBox="62 0 876 565"
        className="h-full max-h-[583px] w-full max-w-[904px] select-none overflow-visible"
        role="img"
        aria-label="G9N9N Remote"
      >
        <defs>
          <filter id="remotePhotoShadow" x="-40%" y="-10%" width="180%" height="125%">
            <feDropShadow
              dx="0"
              dy="18"
              stdDeviation={isDark ? "24" : "20"}
              floodColor={isDark ? "#000000" : "#0F172A"}
              floodOpacity={isDark ? "0.55" : "0.16"}
            />
            <feDropShadow
              dx="0"
              dy="4"
              stdDeviation="6"
              floodColor={isDark ? "#000000" : "#0F172A"}
              floodOpacity={isDark ? "0.35" : "0.08"}
            />
          </filter>
          <filter id="glowBlue" x="-60%" y="-60%" width="220%" height="220%">
            <feDropShadow dx="0" dy="0" stdDeviation="4.5" floodColor={pressedBlue} floodOpacity="0.55" />
          </filter>
        </defs>

        {/* --- Real Google G9N9N Studio Photograph --- */}
        <image
          href={remoteImg}
          x={IMG_X}
          y={IMG_Y}
          width={IMG_W}
          height={IMG_H}
          preserveAspectRatio="xMidYMid meet"
          filter="url(#remotePhotoShadow)"
          className="pointer-events-none"
        />

        {/* --- Pixel-Exact Interactive Hit Zones --- */}
        {HIT_ZONES.map((z) => {
          const pressed = isPressed(z.button);
          const selected = selectedButton === z.button;
          const hovered = hoveredButton === z.button;
          const fill = pressed
            ? "rgba(59, 130, 246, 0.24)"
            : selected
              ? "rgba(59, 130, 246, 0.14)"
              : hovered
                ? isDark
                  ? "rgba(15, 23, 42, 0.18)"
                  : "rgba(15, 23, 42, 0.065)"
                : "transparent";
          const stroke = pressed
            ? pressedBlue
            : selected
              ? pressedBlue
              : hovered
                ? isDark
                  ? "rgba(226, 232, 240, 0.4)"
                  : "rgba(15, 23, 42, 0.28)"
                : "transparent";
          const strokeWidth = pressed || selected ? 1.8 : 1.25;
          const commonProps = {
            fill,
            stroke,
            strokeWidth,
            filter: pressed ? "url(#glowBlue)" : undefined,
            className: "cursor-pointer transition-all duration-100",
            onClick: () => onSelect(z.button),
            onMouseEnter: () => onHover(z.button),
            onMouseLeave: () => onHover(null),
          };

          if (z.kind === "path") {
            return <path key={`hit-${z.button}`} d={z.d} strokeLinejoin="round" {...commonProps} />;
          }
          if (z.kind === "rect") {
            return (
              <rect
                key={`hit-${z.button}`}
                x={z.x}
                y={z.y}
                width={z.w}
                height={z.h}
                rx={z.rx}
                {...commonProps}
              />
            );
          }
          return (
            <circle
              key={`hit-${z.button}`}
              cx={z.cx}
              cy={z.cy}
              r={z.r}
              {...commonProps}
            />
          );
        })}

        {/* --- Crisp Hairline & Smooth Bezier Leader Lines --- */}
        <g pointerEvents="none">
          {CALLOUTS.map((c) => {
            const active = isActive(c.button);
            const pressed = isPressed(c.button);
            const cardEdgeX = c.side === "left" ? LEFT_CARD_END_X : RIGHT_CARD_START_X;
            const stroke = pressed ? pressedBlue : active ? activeLineStroke : idleLineStroke;
            return (
              <g key={`line-${c.button}`}>
                <path
                  d={buildLeaderPath(c)}
                  fill="none"
                  stroke={stroke}
                  strokeWidth={active ? 1.8 : 1.0}
                  strokeOpacity={active ? 1 : 0.75}
                  strokeLinecap="round"
                  strokeLinejoin="round"
                />
                <circle
                  cx={cardEdgeX}
                  cy={c.cy}
                  r={active ? 2.8 : 1.9}
                  fill={pressed ? pressedBlue : active ? activeLineStroke : idleDotFill}
                  fillOpacity={active ? 1 : 0.85}
                />
              </g>
            );
          })}
        </g>

        {/* --- Subtle Micro Anchor Pins on Button Outer Rims --- */}
        <g pointerEvents="none">
          {CALLOUTS.map((c) => {
            const pressed = isPressed(c.button);
            const active = isActive(c.button);
            return (
              <circle
                key={`dot-${c.button}`}
                cx={c.ax}
                cy={c.ay}
                r={active ? 3.4 : 2.1}
                fill={pressed ? pressedBlue : active ? activeLineStroke : anchorIdleFill}
                stroke={anchorStroke}
                strokeWidth="1.25"
              />
            );
          })}
        </g>

        {/* --- Callout Cards --- */}
        {CALLOUTS.map((c) => {
          const mapping = mappings[c.button];
          const selected = selectedButton === c.button;
          const hovered = hoveredButton === c.button;
          const pressed = isPressed(c.button);
          const isCustom = mapping && mapping.action.type !== "Passthrough";
          const badgeText =
            c.button === "Voice" && mapping?.action.type === "VoiceTrigger" && imeHotkey?.length
              ? `${t.editor.tabs.VoiceTrigger} · ${formatHotkey(imeHotkey)}`
              : mapping
                ? summarizeAction(mapping.action)
                : t.common.defaultAction;
          const x = c.side === "left" ? LEFT_CARD_END_X - CARD_WIDTH : RIGHT_CARD_START_X;
          const y = c.cy - CARD_HEIGHT / 2;

          return (
            <foreignObject
              key={`card-${c.button}`}
              x={x}
              y={y}
              width={CARD_WIDTH}
              height={CARD_HEIGHT}
            >
              <button
                type="button"
                onClick={() => onSelect(c.button)}
                onMouseEnter={() => onHover(c.button)}
                onMouseLeave={() => onHover(null)}
                className={[
                  "flex h-full w-full items-center justify-between gap-2 rounded-xl border px-3.5 text-left transition-all duration-100 cursor-pointer",
                  pressed
                    ? "border-blue-600 bg-blue-600 text-white shadow-md shadow-blue-500/25 dark:border-blue-500 dark:bg-blue-500"
                    : selected
                      ? "border-[#0F172A] bg-white text-[#0F172A] shadow-md shadow-slate-900/10 dark:border-slate-300 dark:bg-slate-800 dark:text-slate-100 dark:shadow-black/40"
                      : hovered
                        ? "border-slate-300 bg-white text-[#0F172A] shadow-sm dark:border-slate-700 dark:bg-slate-800/95 dark:text-white"
                        : "border-slate-200/80 bg-white/95 text-[#1E293B] hover:bg-white dark:border-slate-800/90 dark:bg-slate-900/90 dark:text-slate-100 dark:hover:bg-slate-800/95",
                ].join(" ")}
              >
                <span className="shrink-0 text-[12.5px] font-semibold tracking-tight">
                  {buttonLabel(c.button)}
                </span>
                <span className="flex min-w-0 items-center gap-1">
                  {mapping?.long_press?.mode === "Action" && (
                    <span
                      className={[
                        "shrink-0 rounded px-1 py-0.5 text-[9.5px] font-semibold leading-none",
                        pressed
                          ? "bg-white/20 text-white"
                          : "bg-amber-50 text-amber-700 dark:bg-amber-500/15 dark:text-amber-300",
                      ].join(" ")}
                    >
                      {t.status.longPressTag}
                    </span>
                  )}
                  <span
                    className={[
                      "inline-flex min-w-0 items-center gap-1 truncate rounded-md px-2 py-0.5 text-[11px] font-medium",
                      pressed
                        ? "bg-white/20 text-white"
                        : isCustom
                          ? "bg-blue-50 text-blue-700 dark:bg-blue-500/15 dark:text-blue-300"
                          : "bg-slate-100 text-slate-500 dark:bg-slate-800 dark:text-slate-400",
                    ].join(" ")}
                  >
                    <span className="truncate">{badgeText}</span>
                    {mapping?.long_press?.mode === "Repeat" && (
                      <Repeat2 className="h-2.5 w-2.5 shrink-0 opacity-70" />
                    )}
                  </span>
                </span>
              </button>
            </foreignObject>
          );
        })}
      </svg>
    </div>
  );
};
