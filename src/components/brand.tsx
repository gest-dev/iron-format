// Identidade visual do IronFormat (original): porca sextavada dividida em
// aço ("Iron") e ciano ("Format"), atravessada por setas de conversão.
// Mesma geometria de public/ironformat.svg e src-tauri/icons/ironformat.svg.
import { useId } from "react";

const HEX = "128,40 204.2,84 204.2,172 128,216 51.8,172 51.8,84";

export function LogoMark({ className = "size-8", title }: { className?: string; title?: string }) {
  // IDs únicos: o logo pode aparecer mais de uma vez na mesma página.
  const id = useId().replace(/:/g, "");
  const bg = `${id}-bg`;
  const steel = `${id}-steel`;
  const cyan = `${id}-cyan`;
  const left = `${id}-l`;
  const right = `${id}-r`;
  return (
    <svg viewBox="0 0 256 256" className={className} role={title ? "img" : undefined} aria-hidden={title ? undefined : true} aria-label={title}>
      <defs>
        <linearGradient id={bg} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor="#1E293B" />
          <stop offset="1" stopColor="#0B1220" />
        </linearGradient>
        <linearGradient id={steel} x1="0" y1="0" x2="0.6" y2="1">
          <stop offset="0" stopColor="#E2E8F0" />
          <stop offset="0.5" stopColor="#94A3B8" />
          <stop offset="1" stopColor="#475569" />
        </linearGradient>
        <linearGradient id={cyan} x1="0.4" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor="#A5F3FC" />
          <stop offset="0.5" stopColor="#22D3EE" />
          <stop offset="1" stopColor="#0E7490" />
        </linearGradient>
        <clipPath id={left}>
          <rect x="0" y="0" width="128" height="256" />
        </clipPath>
        <clipPath id={right}>
          <rect x="128" y="0" width="128" height="256" />
        </clipPath>
      </defs>
      <rect x="8" y="8" width="240" height="240" rx="56" fill={`url(#${bg})`} />
      <rect x="8.5" y="8.5" width="239" height="239" rx="55.5" fill="none" stroke="#FFFFFF" strokeOpacity="0.08" />
      <g strokeWidth="18" strokeLinejoin="round">
        <polygon clipPath={`url(#${left})`} points={HEX} fill={`url(#${steel})`} stroke={`url(#${steel})`} />
        <polygon clipPath={`url(#${right})`} points={HEX} fill={`url(#${cyan})`} stroke={`url(#${cyan})`} />
      </g>
      <g fill="none" stroke="#0B1220" strokeWidth="16" strokeLinecap="round">
        <path d="M86.65 112.95 A44 44 0 0 1 162 104" />
        <path d="M169.35 143.05 A44 44 0 0 1 94 152" />
      </g>
      <g fill="#0B1220">
        <polygon points="176,122 178,94 150,108" />
        <polygon points="80,134 78,162 106,148" />
      </g>
    </svg>
  );
}

/** Nome da marca: "Iron" no tom do texto, "Format" no acento. */
export function Wordmark({ className = "" }: { className?: string }) {
  return (
    <span className={`font-semibold tracking-tight ${className}`}>
      <span className="text-fg">Iron</span>
      <span className="text-accent-strong">Format</span>
    </span>
  );
}
