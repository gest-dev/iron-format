// Ajudantes compartilhados pelos módulos: listas de formatos vindas das capacidades reais.
import type { ReactNode } from "react";
import type { Capabilities, FileEntry } from "../types/api";

export const isVideo = (f: FileEntry) => f.category === "video";
export const isAudio = (f: FileEntry) => f.category === "audio";
export const isAudioOrVideo = (f: FileEntry) => f.category === "audio" || f.category === "video";
export const isImage = (f: FileEntry) => f.category === "image";
export const isPdf = (f: FileEntry) => f.ext === "pdf";
export const isOffice = (f: FileEntry) => f.category === "document";
export const isArchive = (f: FileEntry) => f.category === "archive";

export const VIDEO_EXTS = ["mp4", "m4v", "mkv", "avi", "mov", "webm", "mpeg", "mpg", "ts", "mts", "m2ts", "3gp", "flv", "wmv", "asf", "vob", "ogv", "mxf", "dv"];
export const AUDIO_EXTS = ["mp3", "aac", "m4a", "wav", "flac", "ogg", "oga", "opus", "wma", "amr", "aiff", "aif", "ac3", "eac3", "mp2", "mka", "ape", "wv", "caf"];
export const IMAGE_EXTS = ["jpg", "jpeg", "png", "webp", "gif", "bmp", "tif", "tiff", "ico", "tga", "avif", "heic", "heif", "svg", "jp2", "psd", "cr2", "nef", "arw", "dng", "jfif"];
export const DOC_EXTS = ["pdf", "doc", "docx", "odt", "rtf", "txt", "xls", "xlsx", "ods", "csv", "ppt", "pptx", "odp", "html", "htm"];
export const ARCHIVE_EXTS = ["zip", "7z", "rar", "tar", "gz", "tgz", "bz2", "tbz2", "xz", "txz", "zst", "tzst", "iso", "cab"];
export const SUB_EXTS = ["srt", "ass", "ssa", "vtt", "sub"];

export type Opt = { value: string; label: string; disabled?: boolean; title?: string };

const FALLBACK_CONTAINERS = ["mp4", "mkv", "webm", "mov", "avi", "mpg", "ts", "3gp", "flv", "wmv", "ogv"];

export function containerOptions(caps: Capabilities | null): Opt[] {
  if (!caps?.video_containers.length) return FALLBACK_CONTAINERS.map((v) => ({ value: v, label: v.toUpperCase() }));
  return caps.video_containers.map((c) => ({
    value: c.id,
    label: c.writable ? c.label : `${c.label} — indisponível`,
    disabled: !c.writable,
    title: c.reason ?? c.note ?? undefined,
  }));
}

export function videoCodecOptions(caps: Capabilities | null, container: string, autoLabel: string): Opt[] {
  const c = caps?.video_containers.find((x) => x.id === container);
  const list: Opt[] = [{ value: "auto", label: autoLabel }];
  for (const v of c?.codecs ?? []) {
    list.push({ value: v.id, label: v.available ? v.label : `${v.label} — sem encoder`, disabled: !v.available });
  }
  if (container !== "webm") list.push({ value: "copy", label: "Copiar sem recodificar" });
  return list;
}

export function audioCodecOptions(caps: Capabilities | null, container: string, autoLabel: string): Opt[] {
  const c = caps?.video_containers.find((x) => x.id === container);
  const list: Opt[] = [{ value: "auto", label: autoLabel }];
  for (const v of c?.audio_codecs ?? []) list.push({ value: v.id, label: v.available ? v.label : `${v.label} — sem encoder`, disabled: !v.available });
  list.push({ value: "copy", label: "Copiar sem recodificar" });
  list.push({ value: "none", label: "Sem áudio" });
  return list;
}

const FALLBACK_AUDIO = ["mp3", "m4a", "aac", "opus", "ogg", "flac", "wav", "aiff", "alac", "wma", "ac3", "mp2"];
export function audioFormatOptions(caps: Capabilities | null): Opt[] {
  if (!caps?.audio_formats.length) return FALLBACK_AUDIO.map((v) => ({ value: v, label: v.toUpperCase() }));
  return caps.audio_formats.map((a) => ({
    value: a.id,
    label: `${a.label}${a.lossless ? " · sem perdas" : ""}${a.writable ? "" : " — indisponível"}`,
    disabled: !a.writable,
    title: a.reason ?? undefined,
  }));
}

export function isLossless(caps: Capabilities | null, fmt: string): boolean {
  return caps?.audio_formats.find((a) => a.id === fmt)?.lossless ?? ["flac", "wav", "aiff", "alac"].includes(fmt);
}

const FALLBACK_IMAGE = ["jpg", "png", "webp", "avif", "gif", "bmp", "tiff", "ico"];
export function imageFormatOptions(caps: Capabilities | null): Opt[] {
  if (!caps?.image_formats.length) return FALLBACK_IMAGE.map((v) => ({ value: v, label: v.toUpperCase() }));
  return caps.image_formats
    .filter((f) => f.id !== "pdf")
    .map((f) => ({ value: f.id, label: f.write ? f.label : `${f.label} — somente leitura`, disabled: !f.write }));
}

export function Grid({ children, cols = 2 }: { children: ReactNode; cols?: 2 | 3 | 4 }) {
  const c = { 2: "md:grid-cols-2", 3: "md:grid-cols-3", 4: "md:grid-cols-4" }[cols];
  return <div className={`grid gap-3 ${c}`}>{children}</div>;
}

export function Advanced({ label, children, open }: { label: string; children: ReactNode; open?: boolean }) {
  return (
    <details className="group rounded-lg border border-line bg-surface-2/50 px-3 py-2" open={open}>
      <summary className="cursor-pointer select-none text-sm font-medium text-fg-muted group-open:mb-3">{label}</summary>
      <div className="flex flex-col gap-3">{children}</div>
    </details>
  );
}

/** Duração do primeiro arquivo selecionado (para limitar campos de tempo). */
export function firstDuration(files: FileEntry[]): number | undefined {
  return files[0]?.duration ?? undefined;
}

export const num = (v: number | null | undefined): number | null => (v === null || v === undefined || Number.isNaN(v) ? null : v);
