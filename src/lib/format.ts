// Formatação e análise de valores exibidos ao usuário.

export function formatBytes(n: number | null | undefined, locale = "pt-BR"): string {
  if (n === null || n === undefined || !Number.isFinite(n) || n < 0) return "—";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let v = n;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  const digits = i === 0 ? 0 : v < 10 ? 1 : 0;
  return `${v.toLocaleString(locale, { maximumFractionDigits: digits, minimumFractionDigits: digits })} ${units[i]}`;
}

/** 3725.4 → "1:02:05"; 65 → "1:05". */
export function formatDuration(s: number | null | undefined): string {
  if (s === null || s === undefined || !Number.isFinite(s) || s < 0) return "—";
  const total = Math.round(s);
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const sec = total % 60;
  const pad = (x: number) => x.toString().padStart(2, "0");
  return h > 0 ? `${h}:${pad(m)}:${pad(sec)}` : `${m}:${pad(sec)}`;
}

/**
 * Aceita "90", "1:30", "01:02:03", "1:30.5" e "1,5" (vírgula decimal).
 * Retorna segundos ou null se inválido.
 */
export function parseTime(input: string): number | null {
  const t = input.trim().replace(",", ".");
  if (!t) return null;
  if (!/^\d+(\.\d+)?$|^\d+:\d{1,2}(\.\d+)?$|^\d+:\d{1,2}:\d{1,2}(\.\d+)?$/.test(t)) return null;
  const parts = t.split(":").map(Number);
  if (parts.some((p) => !Number.isFinite(p))) return null;
  if (parts.length > 1 && parts.slice(1).some((p) => p >= 60)) return null;
  return parts.reduce((acc, p) => acc * 60 + p, 0);
}

export function formatTime(s: number): string {
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = s - h * 3600 - m * 60;
  const pad = (x: number) => x.toString().padStart(2, "0");
  const secStr = Number.isInteger(sec) ? pad(sec) : sec.toFixed(2).padStart(5, "0");
  return `${pad(h)}:${pad(m)}:${secStr}`;
}

export function formatEta(s: number | null | undefined): string {
  if (s === null || s === undefined || !Number.isFinite(s) || s <= 0) return "";
  if (s < 60) return `${Math.ceil(s)} s`;
  return formatDuration(s);
}

export function baseName(p: string): string {
  const parts = p.split("/");
  return parts[parts.length - 1] || p;
}

export function dirName(p: string): string {
  const i = p.lastIndexOf("/");
  return i > 0 ? p.slice(0, i) : "/";
}

export function extOf(p: string): string {
  const b = baseName(p);
  const i = b.lastIndexOf(".");
  return i > 0 ? b.slice(i + 1).toLowerCase() : "";
}

/** Mostra caminhos da pasta pessoal como "~/…" (sem expor o nome do usuário em capturas). */
export function shortPath(p: string, home?: string): string {
  if (home && p.startsWith(home + "/")) return "~" + p.slice(home.length);
  return p.replace(/^\/home\/[^/]+/, "~");
}

export function formatDate(iso: string | null | undefined, locale = "pt-BR"): string {
  if (!iso) return "—";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return d.toLocaleString(locale, { dateStyle: "short", timeStyle: "short" });
}

/**
 * Faixas de páginas no mesmo formato do backend: "1-3,5,7-z" (z/fim = última).
 * Retorna o trecho inválido ou null quando tudo é válido.
 */
export function validateRanges(input: string, total?: number): string | null {
  const parts = input.split(",").map((p) => p.trim()).filter(Boolean);
  const page = (s: string): number | null => {
    const v = s.trim().toLowerCase();
    if (v === "z" || v === "fim") return total ?? Number.MAX_SAFE_INTEGER;
    return /^\d+$/.test(v) ? Number(v) : null;
  };
  for (const part of parts) {
    const [a, b, extra] = part.split("-");
    if (extra !== undefined) return part;
    const x = page(a ?? "");
    const y = b === undefined ? x : page(b);
    if (x === null || y === null || x < 1 || y < 1) return part;
    if (total !== undefined && (x > total || y > total)) return part;
  }
  return null;
}
