import { useEffect, useState } from "react";
import { AudioLines, Combine, Music, Scissors, SplitSquareHorizontal, Tags } from "lucide-react";
import { api, isTauri } from "../lib/api";
import { useI18n } from "../i18n";
import { defineAction, OperationPage, type AnyAction } from "../components/operation";
import { AuxFile } from "../components/files";
import { NumberInput, Select, Slider, TextInput, Toggle } from "../components/ui";
import type { FileEntry } from "../types/api";
import { Advanced, AUDIO_EXTS, audioFormatOptions, Grid, isAudioOrVideo, isLossless, VIDEO_EXTS } from "./shared";
import { transcribe } from "./transcribe";
import { splitBuild, splitForm, trimBuild, trimForm, type SplitOpts } from "./video";

function Waveform({ file }: { file: FileEntry | undefined }) {
  const [src, setSrc] = useState<string | null>(null);
  useEffect(() => {
    setSrc(null);
    if (!file || !isTauri()) return;
    let alive = true;
    api.waveform(file.path, 800, 120).then((s) => alive && setSrc(s)).catch(() => {});
    return () => {
      alive = false;
    };
  }, [file]);
  return src ? <img src={src} alt="" className="h-24 w-full rounded-md bg-surface-2 object-fill" /> : null;
}

interface ConvOpts {
  format: string;
  bitrate_kbps: number | null;
  sample_rate: string;
  channels: string;
  volume_db: number | null;
  normalize: boolean;
  target_lufs: number;
  speed: number;
  fade_in: number | null;
  fade_out: number | null;
  remove_silence: boolean;
  denoise: boolean;
  compressor: boolean;
  strip_metadata: boolean;
}
const convDefaults: ConvOpts = {
  format: "mp3",
  bitrate_kbps: null,
  sample_rate: "",
  channels: "",
  volume_db: null,
  normalize: false,
  target_lufs: -16,
  speed: 1,
  fade_in: null,
  fade_out: null,
  remove_silence: false,
  denoise: false,
  compressor: false,
  strip_metadata: false,
};

const convert = defineAction<ConvOpts>({
  id: "audio_convert",
  label: "audio.convert",
  description: "audio.convert.desc",
  icon: <Music className="size-4" />,
  defaults: convDefaults,
  requires: ["ffmpeg"],
  form: (o, set, ctx) => {
    const { t } = ctx;
    const lossless = isLossless(ctx.caps, o.format);
    return (
      <div className="flex flex-col gap-4">
        <Grid>
          <Select label={t("audio.format")} value={o.format} onChange={(format) => set({ format })} options={audioFormatOptions(ctx.caps)} />
          {!lossless && <NumberInput label={t("audio.bitrate")} value={o.bitrate_kbps} onChange={(bitrate_kbps) => set({ bitrate_kbps })} min={8} max={640} suffix="kbps" placeholder={t("common.auto")} />}
          {lossless && <p className="self-end text-xs text-fg-subtle">{t("audio.losslessHint")}</p>}
        </Grid>
        <Toggle label={t("audio.normalize")} checked={o.normalize} onChange={(normalize) => set({ normalize })} hint={t("audio.normalizeHint")} />
        {o.normalize && <Slider label={t("audio.lufs")} value={o.target_lufs} min={-30} max={-9} step={1} onChange={(target_lufs) => set({ target_lufs })} format={(v) => `${v} LUFS`} />}
        <Advanced label={t("common.advanced")} open={ctx.settings.advanced_mode}>
          <Grid>
            <Select label={t("audio.sampleRate")} value={o.sample_rate} onChange={(sample_rate) => set({ sample_rate })} options={[{ value: "", label: t("common.original") }, ...[8000, 16000, 22050, 32000, 44100, 48000, 96000].map((v) => ({ value: String(v), label: `${v} Hz` }))]} />
            <Select label={t("audio.channels")} value={o.channels} onChange={(channels) => set({ channels })} options={[{ value: "", label: t("common.original") }, { value: "1", label: t("audio.mono") }, { value: "2", label: t("audio.stereo") }]} />
            <NumberInput label={t("video.volume")} value={o.volume_db} onChange={(volume_db) => set({ volume_db })} min={-30} max={30} step={0.5} suffix="dB" placeholder="0" />
            <Slider label={t("edit.speed")} value={o.speed} min={0.5} max={2} step={0.05} onChange={(speed) => set({ speed })} format={(v) => `${v.toFixed(2)}×`} />
            <NumberInput label={t("trim.fadeIn")} value={o.fade_in} onChange={(fade_in) => set({ fade_in })} min={0} max={30} step={0.5} suffix="s" />
            <NumberInput label={t("trim.fadeOut")} value={o.fade_out} onChange={(fade_out) => set({ fade_out })} min={0} max={30} step={0.5} suffix="s" />
          </Grid>
          <Grid>
            <Toggle label={t("audio.silence")} checked={o.remove_silence} onChange={(remove_silence) => set({ remove_silence })} />
            <Toggle label={t("audio.denoise")} checked={o.denoise} onChange={(denoise) => set({ denoise })} />
            <Toggle label={t("audio.compressor")} checked={o.compressor} onChange={(compressor) => set({ compressor })} hint={t("audio.compressorHint")} />
            <Toggle label={t("video.stripMeta")} checked={o.strip_metadata} onChange={(strip_metadata) => set({ strip_metadata })} />
          </Grid>
        </Advanced>
      </div>
    );
  },
  build: (o) => ({
    kind: "audio_convert",
    format: o.format,
    bitrate_kbps: o.bitrate_kbps,
    sample_rate: o.sample_rate ? Number(o.sample_rate) : null,
    channels: o.channels ? Number(o.channels) : null,
    volume_db: o.volume_db,
    normalize: o.normalize,
    target_lufs: o.target_lufs,
    speed: o.speed,
    fade_in: o.fade_in,
    fade_out: o.fade_out,
    remove_silence: o.remove_silence,
    denoise: o.denoise,
    compressor: o.compressor,
    strip_metadata: o.strip_metadata,
  }),
  fromSpec: (spec, d) => {
    const s = spec as unknown as Record<string, unknown>;
    return {
      ...d,
      ...(Object.fromEntries(Object.entries(s).filter(([k]) => k in d && k !== "sample_rate" && k !== "channels")) as Partial<ConvOpts>),
      sample_rate: s.sample_rate ? String(s.sample_rate) : "",
      channels: s.channels ? String(s.channels) : "",
    };
  },
});

const trim = defineAction({
  id: "audio_trim",
  label: "audio.trim",
  description: "audio.trim.desc",
  icon: <Scissors className="size-4" />,
  defaults: { start: 0, end: null, exact: true, fade_in: null, fade_out: null },
  requires: ["ffmpeg"],
  form: trimForm,
  build: trimBuild("audio_trim"),
  extra: (_o, _set, ctx) => <Waveform file={ctx.files[0]} />,
});

const split = defineAction<SplitOpts>({
  id: "audio_split",
  label: "audio.split",
  description: "audio.split.desc",
  icon: <SplitSquareHorizontal className="size-4" />,
  defaults: { mode: "duration", seconds: 600, count: 2, megabytes: 50, exact: true },
  requires: ["ffmpeg"],
  form: (o, s, c) => splitForm(o, s, c, true),
  build: splitBuild("audio_split"),
});

const merge = defineAction<{ container: string; normalize_loudness: boolean }>({
  id: "audio_merge",
  label: "audio.merge",
  description: "audio.merge.desc",
  icon: <Combine className="size-4" />,
  defaults: { container: "mp3", normalize_loudness: false },
  minFiles: 2,
  orderable: true,
  requires: ["ffmpeg"],
  form: (o, set, ctx) => (
    <div className="flex flex-col gap-3">
      <Select label={ctx.t("audio.format")} value={o.container} onChange={(container) => set({ container })} options={audioFormatOptions(ctx.caps)} />
      <Toggle label={ctx.t("audio.mergeNormalize")} checked={o.normalize_loudness} onChange={(normalize_loudness) => set({ normalize_loudness })} />
      <p className="text-xs text-fg-subtle">{ctx.t("merge.order")}</p>
    </div>
  ),
  build: (o) => ({ kind: "audio_merge", container: o.container, fast: false, normalize_loudness: o.normalize_loudness }),
});

const tags = defineAction<{ title: string; artist: string; album: string; year: string; genre: string; track: string; comment: string; cover_path: string; strip_all: boolean }>({
  id: "audio_tags",
  label: "audio.tags",
  description: "audio.tags.desc",
  icon: <Tags className="size-4" />,
  defaults: { title: "", artist: "", album: "", year: "", genre: "", track: "", comment: "", cover_path: "", strip_all: false },
  requires: ["ffmpeg"],
  form: (o, set, ctx) => (
    <div className="flex flex-col gap-3">
      <p className="text-xs text-fg-subtle">{ctx.t("tags.hint")}</p>
      <Grid>
        <TextInput label={ctx.t("tags.title")} value={o.title} onChange={(title) => set({ title })} />
        <TextInput label={ctx.t("tags.artist")} value={o.artist} onChange={(artist) => set({ artist })} />
        <TextInput label={ctx.t("tags.album")} value={o.album} onChange={(album) => set({ album })} />
        <TextInput label={ctx.t("tags.year")} value={o.year} onChange={(year) => set({ year })} />
        <TextInput label={ctx.t("tags.genre")} value={o.genre} onChange={(genre) => set({ genre })} />
        <TextInput label={ctx.t("tags.track")} value={o.track} onChange={(track) => set({ track })} />
      </Grid>
      <TextInput label={ctx.t("tags.comment")} value={o.comment} onChange={(comment) => set({ comment })} />
      <AuxFile label={ctx.t("tags.cover")} value={o.cover_path} onChange={(cover_path) => set({ cover_path })} extensions={["jpg", "jpeg", "png"]} />
      <Toggle label={ctx.t("tags.strip")} checked={o.strip_all} onChange={(strip_all) => set({ strip_all })} />
    </div>
  ),
  build: (o) => {
    const v = (s: string) => (s.trim() ? s.trim() : null);
    return { kind: "audio_tags", title: v(o.title), artist: v(o.artist), album: v(o.album), year: v(o.year), genre: v(o.genre), track: v(o.track), comment: v(o.comment), cover_path: v(o.cover_path), strip_all: o.strip_all };
  },
});

export const AUDIO_ACTIONS: AnyAction[] = [convert, trim, split, merge, tags, transcribe];

export function AudioPage() {
  const { t } = useI18n();
  return (
    <OperationPage
      module="audio"
      title={t("nav.audio")}
      subtitle={t("audio.subtitle")}
      icon={<AudioLines className="size-5" />}
      actions={AUDIO_ACTIONS}
      accept={isAudioOrVideo}
      extensions={[...AUDIO_EXTS, ...VIDEO_EXTS]}
    />
  );
}

