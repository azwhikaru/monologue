import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import type { VoiceStateEvent } from "../types";

export default function ScreenGlowOverlay() {
  const [voice, setVoice] = useState<VoiceStateEvent>({
    active: false,
    hands_free: false,
    level: 0,
  });
  const [size, setSize] = useState(() => ({
    w: window.innerWidth,
    h: window.innerHeight,
  }));
  const gradRef = useRef<SVGLinearGradientElement | null>(null);
  const angleRef = useRef(0);

  useEffect(() => {
    const onResize = () => {
      setSize({ w: window.innerWidth, h: window.innerHeight });
    };
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, []);

  useEffect(() => {
    let unlisten: (() => void) | null = null;
    listen<VoiceStateEvent>("voice-state", (e) => {
      setVoice(e.payload);
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      if (unlisten) unlisten();
    };
  }, []);

  useEffect(() => {
    if (!voice.active) return;
    let rafId = 0;
    let lastTime = performance.now();

    const tick = (now: number) => {
      const dt = Math.min(0.1, (now - lastTime) / 1000);
      lastTime = now;
      angleRef.current = (angleRef.current + dt * 65) % 360;
      if (gradRef.current) {
        gradRef.current.setAttribute(
          "gradientTransform",
          `rotate(${angleRef.current.toFixed(2)} 0.5 0.5)`
        );
      }
      rafId = requestAnimationFrame(tick);
    };

    rafId = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(rafId);
  }, [voice.active]);

  const lvl = Math.min(1, Math.max(0, voice.level));
  const softStrokeWidth = 14 + lvl * 10;
  const softOpacity = 0.76 + lvl * 0.24;

  return (
    <div
      className={[
        "pointer-events-none fixed inset-0 overflow-hidden select-none transition-opacity duration-200",
        voice.active ? "opacity-100" : "opacity-0",
      ].join(" ")}
    >
      <svg
        width={size.w}
        height={size.h}
        viewBox={`0 0 ${size.w} ${size.h}`}
        className="block h-full w-full"
      >
        <defs>
          <linearGradient
            ref={gradRef}
            id="geminiEdgeGrad"
            x1="0%"
            y1="0%"
            x2="100%"
            y2="100%"
            gradientTransform="rotate(0 0.5 0.5)"
          >
            <stop offset="0%" stopColor="#4285F4" />
            <stop offset="28%" stopColor="#38BDF8" />
            <stop offset="54%" stopColor="#818CF8" />
            <stop offset="76%" stopColor="#A855F7" />
            <stop offset="100%" stopColor="#4285F4" />
          </linearGradient>
          <filter id="geminiSoftBlur" x="-5%" y="-5%" width="110%" height="110%">
            <feGaussianBlur stdDeviation="9" />
          </filter>
          <filter id="geminiCrispBlur" x="-5%" y="-5%" width="110%" height="110%">
            <feGaussianBlur stdDeviation="1.2" />
          </filter>
        </defs>

        {/* Layer 1: Soft Feathered Bezel Bloom */}
        <rect
          x={0}
          y={0}
          width={size.w}
          height={size.h}
          fill="none"
          stroke="url(#geminiEdgeGrad)"
          strokeWidth={softStrokeWidth}
          filter="url(#geminiSoftBlur)"
          opacity={softOpacity}
        />

        {/* Layer 2: Crisp Luminous Inner Rim */}
        <rect
          x={1.5}
          y={1.5}
          width={Math.max(0, size.w - 3)}
          height={Math.max(0, size.h - 3)}
          fill="none"
          stroke="url(#geminiEdgeGrad)"
          strokeWidth={3}
          filter="url(#geminiCrispBlur)"
          opacity={0.95}
        />
      </svg>
    </div>
  );
}
