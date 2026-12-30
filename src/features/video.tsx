import { useState } from "react";
import {
  Clapperboard,
  Combine,
  Eye,
  Film,
  FileAudio,
  Gauge,
  ImagePlay,
  Images,
  Captions,

  Radio,
  Scissors,
  SplitSquareHorizontal,
  VolumeX,
  Wand2,
  Wrench,
  Replace,
} from "lucide-react";
import { api, assetUrl, isTauri } from "../lib/api";
import { formatBytes } from "../lib/format";
import { useI18n } from "../i18n";
import { useApp } from "../stores/app";
import { defineAction, err, OperationPage, type AnyAction, type FormCtx } from "../components/operation";
import { AuxFile } from "../components/files";
import { Button, NumberInput, Notice, Segmented, Select, Slider, TextInput, TimeInput, Toggle } from "../components/ui";
import type { FileEntry, OperationSpec, SplitMode } from "../types/api";
import {
  Advanced,
  audioCodecOptions,
  audioFormatOptions,
  containerOptions,
  firstDuration,
  Grid,
  IMAGE_EXTS,
  isImage,
  isVideo,
  SUB_EXTS,
  AUDIO_EXTS,
  VIDEO_EXTS,
  videoCodecOptions,
} from "./shared";
import { transcribe } from "./transcribe";

// ---------- Converter ----------
interface ConvertOpts {
  container: string;
  video_codec: string;
  audio_codec: string;
  height: number | null;
  fit: string;
  aspect: string;
  fps: number | null;
  quality: number;
  mode: "quality" | "size" | "bitrate";
  target_size_mb: number | null;
  video_bitrate_kbps: number | null;
  two_pass: boolean;
  audio_bitrate_kbps: number | null;
  volume_db: number | null;
  keep_subtitles: boolean;
  strip_metadata: boolean;
  faststart: boolean;
  no_upscale: boolean;
  hw: string;
  hw_fallback_cpu: boolean;
  encoder_preset: string;
  keyframe_interval: number | null;
}

const convertDefaults: ConvertOpts = {
  container: "mp4",
  video_codec: "auto",
  audio_codec: "auto",
  height: null,
  fit: "fit",
  aspect: "original",
  fps: null,
  quality: 70,
  mode: "quality",
  target_size_mb: null,
  video_bitrate_kbps: null,
  two_pass: false,
  audio_bitrate_kbps: null,
  volume_db: null,
  keep_subtitles: false,
  strip_metadata: false,
  faststart: true,
  no_upscale: true,
  hw: "auto",
  hw_fallback_cpu: true,
  encoder_preset: "",
  keyframe_interval: null,
};

/** Converte as opções do formulário no objeto VideoConvert do backend. */
export function convertPayload(o: ConvertOpts): Record<string, unknown> {
  return {
    container: o.container,
    video_codec: o.video_codec,
    audio_codec: o.audio_codec,
    height: o.height,
    fit: o.fit,
    aspect: o.aspect,
    fps: o.fps,
    quality: o.mode === "quality" ? o.quality : null,
    target_size_mb: o.mode === "size" ? o.target_size_mb : null,
    video_bitrate_kbps: o.mode === "bitrate" ? o.video_bitrate_kbps : null,
    two_pass: o.mode !== "quality" && o.two_pass,
    audio_bitrate_kbps: o.audio_bitrate_kbps,
    volume_db: o.volume_db,
    keep_subtitles: o.keep_subtitles,
    strip_metadata: o.strip_metadata,
    faststart: o.faststart,
    no_upscale: o.no_upscale,
    hw: o.hw,
    hw_fallback_cpu: o.hw_fallback_cpu,
    encoder_preset: o.encoder_preset || null,
    keyframe_interval: o.keyframe_interval,
  };
}

function convertFromSpec(spec: OperationSpec, d: ConvertOpts): ConvertOpts {
  const s = spec as unknown as Record<string, unknown>;
  const pick = <K extends keyof ConvertOpts>(k: K) => (k in s && s[k] !== undefined ? (s[k] as ConvertOpts[K]) : d[k]);
  const out: ConvertOpts = { ...d };
  (Object.keys(d) as (keyof ConvertOpts)[]).forEach((k) => {
    (out as unknown as Record<string, unknown>)[k] = pick(k);
  });
  out.quality = typeof s.quality === "number" ? s.quality : d.quality;
  out.mode = s.target_size_mb ? "size" : s.video_bitrate_kbps ? "bitrate" : "quality";
  out.encoder_preset = (s.encoder_preset as string) ?? "";
  return out;
}

const RESOLUTIONS = [
  { value: "", label: "Original" },
  { value: "2160", label: "4K (2160p)" },
  { value: "1440", label: "1440p" },
  { value: "1080", label: "Full HD (1080p)" },
  { value: "720", label: "HD (720p)" },
  { value: "480", label: "480p" },
  { value: "360", label: "360p" },
  { value: "240", label: "240p" },
];

function ConvertForm({ o, set, ctx }: { o: ConvertOpts; set: (p: Partial<ConvertOpts>) => void; ctx: FormCtx }) {
  const { t } = ctx;
  const hwOpts = [
    { value: "auto", label: t("video.hw.auto") },
    { value: "cpu", label: t("video.hw.cpu") },
    ...(ctx.caps?.hw ?? []).map((h) => ({
      value: h.id,
      label: h.verified.length ? `${h.label} ✓` : `${h.label} — ${t("video.hw.unverified")}`,
      disabled: !h.verified.length,
      title: h.reason ?? undefined,
    })),
  ];
  return (
    <div className="flex flex-col gap-4">
      <Grid>
        <Select label={t("video.container")} value={o.container} onChange={(container) => set({ container, video_codec: "auto", audio_codec: "auto" })} options={containerOptions(ctx.caps)} />
        <Select label={t("video.resolution")} value={o.height?.toString() ?? ""} onChange={(v) => set({ height: v ? Number(v) : null })} options={RESOLUTIONS.map((r) => ({ ...r, label: r.value ? r.label : t("common.original") }))} />
      </Grid>
      <div className="flex flex-col gap-2">
        <span className="text-xs font-medium text-fg-muted">{t("video.mode")}</span>
        <Segmented
          label={t("video.mode")}
          value={o.mode}
          onChange={(mode) => set({ mode })}
          options={[
            { value: "quality", label: t("video.mode.quality") },
            { value: "size", label: t("video.mode.size") },
            { value: "bitrate", label: t("video.mode.bitrate") },
          ]}
        />
      </div>
      {o.mode === "quality" && (
        <Slider label={t("video.quality")} value={o.quality} min={10} max={100} onChange={(quality) => set({ quality })} format={(v) => (v >= 90 ? t("video.q.max") : v >= 70 ? t("video.q.high") : v >= 50 ? t("video.q.medium") : t("video.q.low")) + ` (${v})`} />
      )}
      {o.mode === "size" && (
        <Grid>
          <NumberInput label={t("video.targetSize")} value={o.target_size_mb} onChange={(target_size_mb) => set({ target_size_mb })} min={1} max={100000} suffix="MB" hint={t("video.targetSizeHint")} />
          <Toggle label={t("video.twoPass")} checked={o.two_pass} onChange={(two_pass) => set({ two_pass })} hint={t("video.twoPassHint")} />
        </Grid>
      )}
      {o.mode === "bitrate" && (
        <Grid>
          <NumberInput label={t("video.bitrate")} value={o.video_bitrate_kbps} onChange={(video_bitrate_kbps) => set({ video_bitrate_kbps })} min={100} max={200000} suffix="kbps" />
          <Toggle label={t("video.twoPass")} checked={o.two_pass} onChange={(two_pass) => set({ two_pass })} />
        </Grid>
      )}
      <Advanced label={t("common.advanced")} open={ctx.settings.advanced_mode}>
        <Grid>
          <Select label={t("video.vcodec")} value={o.video_codec} onChange={(video_codec) => set({ video_codec })} options={videoCodecOptions(ctx.caps, o.container, t("video.codec.auto"))} />
          <Select label={t("video.acodec")} value={o.audio_codec} onChange={(audio_codec) => set({ audio_codec })} options={audioCodecOptions(ctx.caps, o.container, t("video.codec.auto"))} />
          <Select label={t("video.hw")} value={o.hw} onChange={(hw) => set({ hw })} options={hwOpts} hint={t("video.hwHint")} />
          <Select
            label={t("video.fit")}
            value={o.fit}
            onChange={(fit) => set({ fit })}
            options={[
              { value: "fit", label: t("video.fit.fit") },
              { value: "pad", label: t("video.fit.pad") },
              { value: "crop", label: t("video.fit.crop") },
              { value: "stretch", label: t("video.fit.stretch") },
            ]}
          />
          <Select
            label={t("video.aspect")}
            value={o.aspect}
            onChange={(aspect) => set({ aspect })}
            options={["original", "16:9", "9:16", "4:3", "1:1", "4:5", "21:9"].map((v) => ({ value: v, label: v === "original" ? t("common.original") : v }))}
          />
          <NumberInput label={t("video.fps")} value={o.fps} onChange={(fps) => set({ fps })} min={1} max={240} placeholder={t("common.original")} />
          <NumberInput label={t("video.abitrate")} value={o.audio_bitrate_kbps} onChange={(audio_bitrate_kbps) => set({ audio_bitrate_kbps })} min={32} max={640} suffix="kbps" placeholder={t("common.auto")} />
          <NumberInput label={t("video.volume")} value={o.volume_db} onChange={(volume_db) => set({ volume_db })} min={-30} max={30} step={0.5} suffix="dB" placeholder="0" />
          <Select
            label={t("video.speedPreset")}
            value={o.encoder_preset}
            onChange={(encoder_preset) => set({ encoder_preset })}
            options={[
              { value: "", label: t("common.auto") },
              { value: "fast", label: t("video.preset.fast") },
              { value: "medium", label: t("video.preset.medium") },
              { value: "slow", label: t("video.preset.slow") },
            ]}
          />
          <NumberInput label={t("video.gop")} value={o.keyframe_interval} onChange={(keyframe_interval) => set({ keyframe_interval })} min={1} max={1000} placeholder={t("common.auto")} />
        </Grid>
        <Grid>
          <Toggle label={t("video.noUpscale")} checked={o.no_upscale} onChange={(no_upscale) => set({ no_upscale })} />
          <Toggle label={t("video.keepSubs")} checked={o.keep_subtitles} onChange={(keep_subtitles) => set({ keep_subtitles })} />
          <Toggle label={t("video.stripMeta")} checked={o.strip_metadata} onChange={(strip_metadata) => set({ strip_metadata })} />
          <Toggle label={t("video.faststart")} checked={o.faststart} onChange={(faststart) => set({ faststart })} hint={t("video.faststartHint")} />
          <Toggle label={t("video.hwFallback")} checked={o.hw_fallback_cpu} onChange={(hw_fallback_cpu) => set({ hw_fallback_cpu })} />
        </Grid>
      </Advanced>
    </div>
  );
}

/** Prévia antes/depois com amostra real codificada e estimativa de tamanho. */
function Preview({ file, convert }: { file: FileEntry | undefined; convert: Record<string, unknown> }) {
  const { t, locale } = useI18n();
  const { fail } = useApp();
  const [start, setStart] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);
  const [res, setRes] = useState<{ before: string; after: string; est?: number | null; note?: string | null; sample?: number | null } | null>(null);
  if (!file || !isTauri()) return null;
  const run = async () => {
    setBusy(true);
    try {
      const at = start ?? Math.min(10, (file.duration ?? 0) / 3);
      const [before, r] = await Promise.all([api.frameAt(file.path, at, 480), api.preparePreview(file.path, at, 6, convert)]);
      setRes({ before, after: await assetUrl(r.path), est: r.estimated_total_bytes, note: r.note, sample: r.sample_bytes });
    } catch (e) {
      fail(e);
    } finally {
      setBusy(false);
    }
  };
  return (
    <div className="flex flex-col gap-3 rounded-lg border border-line p-3">
      <div className="flex flex-wrap items-end gap-3">
        <div className="w-40">
          <TimeInput label={t("preview.at")} value={start} onChange={setStart} max={file.duration ?? undefined} optional />
        </div>
        <Button icon={<Eye className="size-4" />} busy={busy} onClick={run}>
          {t("preview.make")}
        </Button>
      </div>
      {res && (
        <>
          <div className="grid gap-2 md:grid-cols-2">
            <figure>
              <img src={res.before} alt={t("preview.before")} className="w-full rounded-md" />
              <figcaption className="mt-1 text-xs text-fg-subtle">{t("preview.before")}</figcaption>
            </figure>
            <figure>
              <video src={res.after} controls muted className="w-full rounded-md" />
              <figcaption className="mt-1 text-xs text-fg-subtle">{t("preview.after")}</figcaption>
            </figure>
          </div>
          {res.est ? <Notice title={t("preview.estimate", { size: formatBytes(res.est, locale) })}>{res.note ?? t("preview.estimateHint")}</Notice> : res.note && <Notice>{res.note}</Notice>}
        </>
      )}
    </div>
  );
}

// ---------- Ações ----------
const convert = defineAction<ConvertOpts>({
  id: "video_convert",
  label: "video.convert",
  description: "video.convert.desc",
  icon: <Film className="size-4" />,
  defaults: convertDefaults,
  requires: ["ffmpeg"],
  form: (o, set, ctx) => <ConvertForm o={o} set={set} ctx={ctx} />,
  build: (o, ctx) => {
    if (o.mode === "size" && !o.target_size_mb) return err(ctx.t("video.err.size"));
    if (o.mode === "bitrate" && !o.video_bitrate_kbps) return err(ctx.t("video.err.bitrate"));
    return { kind: "video_convert", ...convertPayload(o) };
  },
  fromSpec: convertFromSpec,
  extra: (o, _set, ctx) => <Preview file={ctx.files[0]} convert={convertPayload(o)} />,
});

interface TrimOpts {
  start: number | null;
  end: number | null;
  exact: boolean;
  fade_in: number | null;
  fade_out: number | null;
}
const trimDefaults: TrimOpts = { start: 0, end: null, exact: false, fade_in: null, fade_out: null };
export function trimForm(o: TrimOpts, set: (p: Partial<TrimOpts>) => void, ctx: FormCtx) {
  const d = firstDuration(ctx.files);
  return (
    <div className="flex flex-col gap-3">
      <Grid>
        <TimeInput label={ctx.t("trim.start")} value={o.start} onChange={(start) => set({ start })} max={d} />
        <TimeInput label={ctx.t("trim.end")} value={o.end} onChange={(end) => set({ end })} max={d} optional hint={ctx.t("trim.endHint")} />
      </Grid>
      <Toggle label={ctx.t("trim.exact")} checked={o.exact} onChange={(exact) => set({ exact })} hint={ctx.t("trim.exactHint")} />
      <Grid>
        <NumberInput label={ctx.t("trim.fadeIn")} value={o.fade_in} onChange={(fade_in) => set({ fade_in, exact: fade_in ? true : o.exact })} min={0} max={30} step={0.5} suffix="s" />
        <NumberInput label={ctx.t("trim.fadeOut")} value={o.fade_out} onChange={(fade_out) => set({ fade_out, exact: fade_out ? true : o.exact })} min={0} max={30} step={0.5} suffix="s" />
      </Grid>
    </div>
  );
}
export function trimBuild(kind: "video_trim" | "audio_trim") {
  return (o: TrimOpts, ctx: FormCtx): OperationSpec | { error: string } => {
    const s = o.start ?? 0;
    if (o.end !== null && o.end <= s) return err(ctx.t("trim.err.order"));
    const d = firstDuration(ctx.files);
    if (d !== undefined && s >= d) return err(ctx.t("trim.err.start"));
    return { kind, start: s, end: o.end, exact: o.exact || !!o.fade_in || !!o.fade_out, fade_in: o.fade_in, fade_out: o.fade_out };
  };
}

const trim = defineAction<TrimOpts>({
  id: "video_trim",
  label: "video.trim",
  description: "video.trim.desc",
  icon: <Scissors className="size-4" />,
  defaults: trimDefaults,
  requires: ["ffmpeg"],
  form: trimForm,
  build: trimBuild("video_trim"),
});

export interface SplitOpts {
  mode: "duration" | "parts" | "size";
  seconds: number | null;
  count: number | null;
  megabytes: number | null;
  exact: boolean;
}
const splitDefaults: SplitOpts = { mode: "duration", seconds: 600, count: 2, megabytes: 100, exact: false };
export function splitForm(o: SplitOpts, set: (p: Partial<SplitOpts>) => void, ctx: FormCtx, audio = false) {
  return (
    <div className="flex flex-col gap-3">
      <Segmented
        label={ctx.t("split.mode")}
        value={o.mode}
        onChange={(mode) => set({ mode })}
        options={[
          { value: "duration", label: ctx.t("split.byDuration") },
          { value: "parts", label: ctx.t("split.byParts") },
          { value: "size", label: ctx.t("split.bySize") },
        ]}
      />
      {o.mode === "duration" && <TimeInput label={ctx.t("split.every")} value={o.seconds} onChange={(seconds) => set({ seconds })} />}
      {o.mode === "parts" && <NumberInput label={ctx.t("split.parts")} value={o.count} onChange={(count) => set({ count })} min={2} max={500} />}
      {o.mode === "size" && <NumberInput label={ctx.t("split.size")} value={o.megabytes} onChange={(megabytes) => set({ megabytes })} min={1} max={100000} suffix="MB" />}
      {!audio && <Toggle label={ctx.t("split.exact")} checked={o.exact} onChange={(exact) => set({ exact })} hint={ctx.t("split.exactHint")} />}
    </div>
  );
}
export function splitBuild(kind: "video_split" | "audio_split") {
  return (o: SplitOpts, ctx: FormCtx): OperationSpec | { error: string } => {
    let m: SplitMode;
    if (o.mode === "duration") {
      if (!o.seconds || o.seconds < 1) return err(ctx.t("split.err"));
      m = { mode: "duration", seconds: o.seconds };
    } else if (o.mode === "parts") {
      if (!o.count || o.count < 2) return err(ctx.t("split.err"));
      m = { mode: "parts", count: o.count };
    } else {
      if (!o.megabytes || o.megabytes < 1) return err(ctx.t("split.err"));
      m = { mode: "size", megabytes: o.megabytes };
    }
    return { kind, exact: o.exact, ...m } as OperationSpec;
  };
}
const split = defineAction<SplitOpts>({
  id: "video_split",
  label: "video.split",
  description: "video.split.desc",
  icon: <SplitSquareHorizontal className="size-4" />,
  defaults: splitDefaults,
  requires: ["ffmpeg"],
  form: (o, s, c) => splitForm(o, s, c),
  build: splitBuild("video_split"),
  fromSpec: (spec, d) => ({ ...d, ...(spec as unknown as Partial<SplitOpts>) }),
});

const merge = defineAction<{ container: string; fast: boolean }>({
  id: "video_merge",
  label: "video.merge",
  description: "video.merge.desc",
  icon: <Combine className="size-4" />,
  defaults: { container: "mp4", fast: true },
  minFiles: 2,
  orderable: true,
  requires: ["ffmpeg"],
  form: (o, set, ctx) => (
    <div className="flex flex-col gap-3">
      <Select label={ctx.t("video.container")} value={o.container} onChange={(container) => set({ container })} options={containerOptions(ctx.caps)} />
      <Toggle label={ctx.t("merge.fast")} checked={o.fast} onChange={(fast) => set({ fast })} hint={ctx.t("merge.fastHint")} />
      <p className="text-xs text-fg-subtle">{ctx.t("merge.order")}</p>
    </div>
  ),
  build: (o) => ({ kind: "video_merge", container: o.container, fast: o.fast }),
});

interface EditOpts {
  container: string;
  rotate: number;
  hflip: boolean;
  vflip: boolean;
  brightness: number;
  contrast: number;
  saturation: number;
  speed: number;
  denoise: boolean;
  deinterlace: boolean;
  sharpen: number;
  wm_text: string;
  wm_image: string;
  wm_position: string;
  wm_opacity: number;
  crop: boolean;
  cx: number | null;
  cy: number | null;
  cw: number | null;
  ch: number | null;
  hide: boolean;
  hx: number | null;
  hy: number | null;
  hw: number | null;
  hh: number | null;
  hide_mode: string;
}
const editDefaults: EditOpts = {
  container: "mp4",
  rotate: 0,
  hflip: false,
  vflip: false,
  brightness: 0,
  contrast: 1,
  saturation: 1,
  speed: 1,
  denoise: false,
  deinterlace: false,
  sharpen: 0,
  wm_text: "",
  wm_image: "",
  wm_position: "bottom_right",
  wm_opacity: 0.7,
  crop: false,
  cx: 0,
  cy: 0,
  cw: null,
  ch: null,
  hide: false,
  hx: 0,
  hy: 0,
  hw: null,
  hh: null,
  hide_mode: "blur",
};
const rect = (x: number | null, y: number | null, w: number | null, h: number | null) => (w && h ? { x: x ?? 0, y: y ?? 0, w, h } : null);
const POSITIONS = ["top_left", "top_right", "bottom_left", "bottom_right", "center"] as const;

const edit = defineAction<EditOpts>({
  id: "video_edit",
  label: "video.edit",
  description: "video.edit.desc",
  icon: <Wand2 className="size-4" />,
  defaults: editDefaults,
  requires: ["ffmpeg"],
  form: (o, set, ctx) => {
    const { t } = ctx;
    return (
      <div className="flex flex-col gap-4">
        <Grid>
          <Select label={t("video.container")} value={o.container} onChange={(container) => set({ container })} options={containerOptions(ctx.caps)} />
          <Select label={t("edit.rotate")} value={String(o.rotate)} onChange={(v) => set({ rotate: Number(v) })} options={[0, 90, 180, 270].map((v) => ({ value: String(v), label: `${v}°` }))} />
          <Toggle label={t("edit.hflip")} checked={o.hflip} onChange={(hflip) => set({ hflip })} />
          <Toggle label={t("edit.vflip")} checked={o.vflip} onChange={(vflip) => set({ vflip })} />
        </Grid>
        <Grid>
          <Slider label={t("edit.brightness")} value={o.brightness} min={-0.5} max={0.5} step={0.05} onChange={(brightness) => set({ brightness })} format={(v) => v.toFixed(2)} />
          <Slider label={t("edit.contrast")} value={o.contrast} min={0.5} max={2} step={0.05} onChange={(contrast) => set({ contrast })} format={(v) => v.toFixed(2)} />
          <Slider label={t("edit.saturation")} value={o.saturation} min={0} max={3} step={0.05} onChange={(saturation) => set({ saturation })} format={(v) => v.toFixed(2)} />
          <Slider label={t("edit.speed")} value={o.speed} min={0.25} max={4} step={0.25} onChange={(speed) => set({ speed })} format={(v) => `${v}×`} />
          <Slider label={t("edit.sharpen")} value={o.sharpen} min={0} max={2} step={0.1} onChange={(sharpen) => set({ sharpen })} format={(v) => v.toFixed(1)} />
        </Grid>
        <Grid>
          <Toggle label={t("edit.denoise")} checked={o.denoise} onChange={(denoise) => set({ denoise })} />
          <Toggle label={t("edit.deinterlace")} checked={o.deinterlace} onChange={(deinterlace) => set({ deinterlace })} />
        </Grid>
        <Advanced label={t("edit.watermark")}>
          <TextInput label={t("edit.wmText")} value={o.wm_text} onChange={(wm_text) => set({ wm_text })} />
          <AuxFile label={t("edit.wmImage")} value={o.wm_image} onChange={(wm_image) => set({ wm_image })} extensions={["png", "jpg", "jpeg", "webp", "svg"]} />
          <Grid>
            <Select label={t("edit.position")} value={o.wm_position} onChange={(wm_position) => set({ wm_position })} options={POSITIONS.map((p) => ({ value: p, label: t(`pos.${p}`) }))} />
            <Slider label={t("edit.opacity")} value={o.wm_opacity} min={0.1} max={1} step={0.05} onChange={(wm_opacity) => set({ wm_opacity })} format={(v) => `${Math.round(v * 100)}%`} />
          </Grid>
        </Advanced>
        <Advanced label={t("edit.crop")}>
          <Toggle label={t("edit.cropEnable")} checked={o.crop} onChange={(crop) => set({ crop })} />
          {o.crop && (
            <Grid cols={4}>
              <NumberInput label="X" value={o.cx} onChange={(cx) => set({ cx })} min={0} />
              <NumberInput label="Y" value={o.cy} onChange={(cy) => set({ cy })} min={0} />
              <NumberInput label={t("common.width")} value={o.cw} onChange={(cw) => set({ cw })} min={16} />
              <NumberInput label={t("common.height")} value={o.ch} onChange={(ch) => set({ ch })} min={16} />
            </Grid>
          )}
        </Advanced>
        <Advanced label={t("edit.hide")}>
          <Toggle label={t("edit.hideEnable")} checked={o.hide} onChange={(hide) => set({ hide })} hint={t("edit.hideHint")} />
          {o.hide && (
            <>
              <Grid cols={4}>
                <NumberInput label="X" value={o.hx} onChange={(hx) => set({ hx })} min={0} />
                <NumberInput label="Y" value={o.hy} onChange={(hy) => set({ hy })} min={0} />
                <NumberInput label={t("common.width")} value={o.hw} onChange={(hw) => set({ hw })} min={4} />
                <NumberInput label={t("common.height")} value={o.hh} onChange={(hh) => set({ hh })} min={4} />
              </Grid>
              <Select label={t("edit.hideMode")} value={o.hide_mode} onChange={(hide_mode) => set({ hide_mode })} options={[{ value: "blur", label: t("edit.blur") }, { value: "pixelate", label: t("edit.pixelate") }, { value: "delogo", label: t("edit.delogo") }]} />
            </>
          )}
        </Advanced>
      </div>
    );
  },
  build: (o, ctx) => {
    const v = ctx.files[0];
    const crop = o.crop ? rect(o.cx, o.cy, o.cw, o.ch) : null;
    if (o.crop && !crop) return err(ctx.t("edit.err.crop"));
    if (crop && v?.width && v.height && (crop.x + crop.w > v.width || crop.y + crop.h > v.height)) return err(ctx.t("edit.err.cropBounds", { w: v.width, h: v.height }));
    const hide = o.hide ? rect(o.hx, o.hy, o.hw, o.hh) : null;
    if (o.hide && !hide) return err(ctx.t("edit.err.crop"));
    const wm = o.wm_text.trim() || o.wm_image ? { text: o.wm_text.trim() || null, image_path: o.wm_image || null, position: o.wm_position, opacity: o.wm_opacity } : null;
    return {
      kind: "video_edit",
      container: o.container,
      rotate: o.rotate,
      hflip: o.hflip,
      vflip: o.vflip,
      brightness: o.brightness,
      contrast: o.contrast,
      saturation: o.saturation,
      speed: o.speed,
      sharpen: o.sharpen,
      denoise: o.denoise,
      deinterlace: o.deinterlace,
      crop,
      hide_region: hide,
      hide_mode: o.hide_mode,
      watermark: wm,
    };
  },
});

const extractAudio = defineAction<{ format: string; bitrate_kbps: number | null; normalize: boolean }>({
  id: "video_extract_audio",
  label: "video.extractAudio",
  description: "video.extractAudio.desc",
  icon: <FileAudio className="size-4" />,
  defaults: { format: "mp3", bitrate_kbps: null, normalize: false },
  requires: ["ffmpeg"],
  form: (o, set, ctx) => (
    <Grid>
      <Select label={ctx.t("audio.format")} value={o.format} onChange={(format) => set({ format })} options={audioFormatOptions(ctx.caps)} />
      <NumberInput label={ctx.t("audio.bitrate")} value={o.bitrate_kbps} onChange={(bitrate_kbps) => set({ bitrate_kbps })} min={32} max={640} suffix="kbps" placeholder={ctx.t("common.auto")} />
      <Toggle label={ctx.t("audio.normalize")} checked={o.normalize} onChange={(normalize) => set({ normalize })} hint={ctx.t("audio.normalizeHint")} />
    </Grid>
  ),
  build: (o) => ({ kind: "video_extract_audio", format: o.format, bitrate_kbps: o.bitrate_kbps, normalize: o.normalize }),
});

const removeAudio = defineAction<Record<string, never>>({
  id: "video_remove_audio",
  label: "video.removeAudio",
  description: "video.removeAudio.desc",
  icon: <VolumeX className="size-4" />,
  defaults: {},
  requires: ["ffmpeg"],
  build: () => ({ kind: "video_remove_audio", container: "" }),
});

const replaceAudio = defineAction<{ audio_path: string; mix: boolean; original_volume: number; shortest: boolean }>({
  id: "video_replace_audio",
  label: "video.replaceAudio",
  description: "video.replaceAudio.desc",
  icon: <Replace className="size-4" />,
  defaults: { audio_path: "", mix: false, original_volume: 0.3, shortest: true },
  requires: ["ffmpeg"],
  form: (o, set, ctx) => (
    <div className="flex flex-col gap-3">
      <AuxFile label={ctx.t("replace.audio")} value={o.audio_path} onChange={(audio_path) => set({ audio_path })} extensions={AUDIO_EXTS} />
      <Toggle label={ctx.t("replace.mix")} checked={o.mix} onChange={(mix) => set({ mix })} hint={ctx.t("replace.mixHint")} />
      {o.mix && <Slider label={ctx.t("replace.origVolume")} value={o.original_volume} min={0} max={1} step={0.05} onChange={(original_volume) => set({ original_volume })} format={(v) => `${Math.round(v * 100)}%`} />}
      <Toggle label={ctx.t("replace.shortest")} checked={o.shortest} onChange={(shortest) => set({ shortest })} />
    </div>
  ),
  build: (o, ctx) => (o.audio_path ? { kind: "video_replace_audio", ...o } : err(ctx.t("replace.err"))),
});

const subtitles = defineAction<{ subtitle_path: string; burn: boolean; font_size: number; language: string }>({
  id: "video_subtitles",
  label: "video.subtitles",
  description: "video.subtitles.desc",
  icon: <Captions className="size-4" />,
  defaults: { subtitle_path: "", burn: false, font_size: 24, language: "por" },
  requires: ["ffmpeg"],
  form: (o, set, ctx) => (
    <div className="flex flex-col gap-3">
      <AuxFile label={ctx.t("subs.file")} value={o.subtitle_path} onChange={(subtitle_path) => set({ subtitle_path })} extensions={SUB_EXTS} />
      <Segmented label={ctx.t("subs.mode")} value={o.burn ? "burn" : "embed"} onChange={(v) => set({ burn: v === "burn" })} options={[{ value: "embed", label: ctx.t("subs.embed") }, { value: "burn", label: ctx.t("subs.burn") }]} />
      <p className="text-xs text-fg-subtle">{o.burn ? ctx.t("subs.burnHint") : ctx.t("subs.embedHint")}</p>
      <Grid>
        {o.burn ? (
          <NumberInput label={ctx.t("subs.fontSize")} value={o.font_size} onChange={(v) => set({ font_size: v ?? 24 })} min={8} max={96} />
        ) : (
          <TextInput label={ctx.t("subs.lang")} value={o.language} onChange={(language) => set({ language })} hint="por, eng, spa…" />
        )}
      </Grid>
    </div>
  ),
  build: (o, ctx) => (o.subtitle_path ? { kind: "video_subtitles", subtitle_path: o.subtitle_path, burn: o.burn, font_size: o.font_size, language: o.language || null } : err(ctx.t("subs.err"))),
});

const extractSubs = defineAction<{ format: string }>({
  id: "video_extract_subtitles",
  label: "video.extractSubs",
  description: "video.extractSubs.desc",
  icon: <Captions className="size-4" />,
  defaults: { format: "srt" },
  requires: ["ffmpeg"],
  form: (o, set, ctx) => <Select label={ctx.t("audio.format")} value={o.format} onChange={(format) => set({ format })} options={["srt", "ass", "vtt"].map((v) => ({ value: v, label: v.toUpperCase() }))} hint={ctx.t("subs.bitmapHint")} />,
  build: (o) => ({ kind: "video_extract_subtitles", format: o.format }),
});

const gif = defineAction<{ fps: number; width: number; start: number | null; duration: number | null; format: string }>({
  id: "video_to_gif",
  label: "video.gif",
  description: "video.gif.desc",
  icon: <ImagePlay className="size-4" />,
  defaults: { fps: 12, width: 480, start: 0, duration: 5, format: "gif" },
  requires: ["ffmpeg"],
  form: (o, set, ctx) => (
    <Grid>
      <Select label={ctx.t("audio.format")} value={o.format} onChange={(format) => set({ format })} options={[{ value: "gif", label: "GIF" }, { value: "webp", label: "WebP animado" }]} />
      <NumberInput label={ctx.t("common.width")} value={o.width} onChange={(v) => set({ width: v ?? 480 })} min={64} max={1920} suffix="px" />
      <NumberInput label={ctx.t("video.fps")} value={o.fps} onChange={(v) => set({ fps: v ?? 12 })} min={1} max={50} />
      <TimeInput label={ctx.t("trim.start")} value={o.start} onChange={(start) => set({ start })} max={firstDuration(ctx.files)} />
      <NumberInput label={ctx.t("gif.duration")} value={o.duration} onChange={(duration) => set({ duration })} min={0.5} max={120} step={0.5} suffix="s" hint={ctx.t("gif.durationHint")} />
    </Grid>
  ),
  build: (o) => ({ kind: "video_to_gif", fps: o.fps, width: o.width, start: o.start ?? 0, duration: o.duration, format: o.format, loop_count: 0 }),
});

const frames = defineAction<{ mode: "every" | "at" | "contact_sheet"; seconds: number; time: number | null; format: string; columns: number; rows: number }>({
  id: "video_frames",
  label: "video.frames",
  description: "video.frames.desc",
  icon: <Images className="size-4" />,
  defaults: { mode: "at", seconds: 10, time: 0, format: "jpg", columns: 4, rows: 4 },
  requires: ["ffmpeg"],
  form: (o, set, ctx) => (
    <div className="flex flex-col gap-3">
      <Segmented label={ctx.t("frames.mode")} value={o.mode} onChange={(mode) => set({ mode })} options={[{ value: "at", label: ctx.t("frames.at") }, { value: "every", label: ctx.t("frames.every") }, { value: "contact_sheet", label: ctx.t("frames.sheet") }]} />
      <Grid>
        {o.mode === "at" && <TimeInput label={ctx.t("frames.time")} value={o.time} onChange={(time) => set({ time })} max={firstDuration(ctx.files)} />}
        {o.mode === "every" && <NumberInput label={ctx.t("frames.interval")} value={o.seconds} onChange={(v) => set({ seconds: v ?? 10 })} min={0.1} max={3600} suffix="s" />}
        {o.mode !== "contact_sheet" && <Select label={ctx.t("audio.format")} value={o.format} onChange={(format) => set({ format })} options={["jpg", "png", "webp"].map((v) => ({ value: v, label: v.toUpperCase() }))} />}
        {o.mode === "contact_sheet" && (
          <>
            <NumberInput label={ctx.t("frames.cols")} value={o.columns} onChange={(v) => set({ columns: v ?? 4 })} min={1} max={10} />
            <NumberInput label={ctx.t("frames.rows")} value={o.rows} onChange={(v) => set({ rows: v ?? 4 })} min={1} max={10} />
          </>
        )}
      </Grid>
    </div>
  ),
  build: (o) =>
    o.mode === "at"
      ? { kind: "video_frames", mode: "at", time: o.time ?? 0, format: o.format }
      : o.mode === "every"
        ? { kind: "video_frames", mode: "every", seconds: o.seconds, format: o.format }
        : { kind: "video_frames", mode: "contact_sheet", columns: o.columns, rows: o.rows, width: 1600 },
});

const remux = defineAction<{ container: string; repair: boolean }>({
  id: "video_remux",
  kinds: ["video_repair"],
  label: "video.remux",
  description: "video.remux.desc",
  icon: <Wrench className="size-4" />,
  defaults: { container: "mkv", repair: false },
  requires: ["ffmpeg"],
  form: (o, set, ctx) => (
    <div className="flex flex-col gap-3">
      <Select label={ctx.t("video.container")} value={o.container} onChange={(container) => set({ container })} options={containerOptions(ctx.caps)} />
      <Toggle label={ctx.t("remux.repair")} checked={o.repair} onChange={(repair) => set({ repair })} hint={ctx.t("remux.repairHint")} />
      <Notice>{ctx.t("remux.hint")}</Notice>
    </div>
  ),
  build: (o) => ({ kind: o.repair ? "video_repair" : "video_remux", container: o.container }),
  fromSpec: (spec, d) => ({ ...d, container: String((spec as unknown as { container?: string }).container ?? d.container), repair: spec.kind === "video_repair" }),
});

const hls = defineAction<{ segment_seconds: number; r1080: boolean; r720: boolean; r480: boolean; r360: boolean }>({
  id: "video_hls",
  label: "video.hls",
  description: "video.hls.desc",
  icon: <Radio className="size-4" />,
  defaults: { segment_seconds: 6, r1080: false, r720: true, r480: true, r360: false },
  requires: ["ffmpeg"],
  form: (o, set, ctx) => (
    <div className="flex flex-col gap-3">
      <NumberInput label={ctx.t("hls.segment")} value={o.segment_seconds} onChange={(v) => set({ segment_seconds: v ?? 6 })} min={2} max={30} suffix="s" />
      <Grid cols={4}>
        <Toggle label="1080p" checked={o.r1080} onChange={(r1080) => set({ r1080 })} />
        <Toggle label="720p" checked={o.r720} onChange={(r720) => set({ r720 })} />
        <Toggle label="480p" checked={o.r480} onChange={(r480) => set({ r480 })} />
        <Toggle label="360p" checked={o.r360} onChange={(r360) => set({ r360 })} />
      </Grid>
    </div>
  ),
  build: (o, ctx) => {
    const r = [o.r1080 && 1080, o.r720 && 720, o.r480 && 480, o.r360 && 360].filter(Boolean) as number[];
    return r.length ? { kind: "video_hls", segment_seconds: o.segment_seconds, renditions: r } : err(ctx.t("hls.err"));
  },
});

const imagesToVideo = defineAction<{ seconds_per_image: number; width: number; height: number; audio_path: string; fps: number }>({
  id: "images_to_video",
  label: "video.slideshow",
  description: "video.slideshow.desc",
  icon: <Clapperboard className="size-4" />,
  defaults: { seconds_per_image: 3, width: 1920, height: 1080, audio_path: "", fps: 30 },
  minFiles: 1,
  orderable: true,
  accept: isImage,
  requires: ["ffmpeg"],
  form: (o, set, ctx) => (
    <div className="flex flex-col gap-3">
      <Grid>
        <NumberInput label={ctx.t("slides.seconds")} value={o.seconds_per_image} onChange={(v) => set({ seconds_per_image: v ?? 3 })} min={0.5} max={60} step={0.5} suffix="s" />
        <Select label={ctx.t("video.resolution")} value={`${o.width}x${o.height}`} onChange={(v) => { const [w, h] = v.split("x").map(Number); set({ width: w, height: h }); }} options={[{ value: "1920x1080", label: "1920×1080" }, { value: "1280x720", label: "1280×720" }, { value: "1080x1920", label: "1080×1920 (vertical)" }, { value: "1080x1080", label: "1080×1080" }]} />
      </Grid>
      <AuxFile label={ctx.t("slides.music")} value={o.audio_path} onChange={(audio_path) => set({ audio_path })} extensions={AUDIO_EXTS} />
    </div>
  ),
  build: (o) => ({ kind: "images_to_video", seconds_per_image: o.seconds_per_image, width: o.width, height: o.height, audio_path: o.audio_path || null, fps: o.fps, container: "mp4" }),
});

export const VIDEO_ACTIONS: AnyAction[] = [convert, trim, split, merge, edit, extractAudio, removeAudio, replaceAudio, subtitles, extractSubs, transcribe, gif, frames, remux, hls, imagesToVideo];

export function VideoPage() {
  const { t } = useI18n();
  return (
    <OperationPage
      module="video"
      title={t("nav.video")}
      subtitle={t("video.subtitle")}
      icon={<Gauge className="size-5" />}
      actions={VIDEO_ACTIONS}
      accept={isVideo}
      extensions={[...VIDEO_EXTS, ...IMAGE_EXTS]}
    />
  );
}

