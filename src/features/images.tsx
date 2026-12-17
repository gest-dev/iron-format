import { FileImage, Grid3x3, Image as ImageIcon, ImageDown, Shapes } from "lucide-react";
import { useI18n, type TKey } from "../i18n";
import { defineAction, err, OperationPage, type AnyAction } from "../components/operation";
import { AuxFile } from "../components/files";
import { NumberInput, Segmented, Select, Slider, TextInput, Toggle } from "../components/ui";
import { Advanced, Grid, IMAGE_EXTS, imageFormatOptions, isImage } from "./shared";

interface ConvOpts {
  format: string;
  quality: number;
  resize: "none" | "pixels" | "percent" | "max_side";
  width: number | null;
  height: number | null;
  percent: number | null;
  max_side: number | null;
  fit: string;
  no_upscale: boolean;
  target_size_kb: number | null;
  rotate: number;
  flip: boolean;
  flop: boolean;
  grayscale: boolean;
  brightness: number;
  contrast: number;
  saturation: number;
  sharpen: number;
  border: number;
  border_color: string;
  background: string;
  watermark_text: string;
  watermark_image: string;
  watermark_position: string;
  watermark_opacity: number;
  strip_metadata: boolean;
  strip_gps: boolean;
  preserve_animation: boolean;
  rename_template: string;
}

const defaults: ConvOpts = {
  format: "jpg",
  quality: 85,
  resize: "none",
  width: null,
  height: null,
  percent: 50,
  max_side: 1920,
  fit: "fit",
  no_upscale: true,
  target_size_kb: null,
  rotate: 0,
  flip: false,
  flop: false,
  grayscale: false,
  brightness: 0,
  contrast: 0,
  saturation: 100,
  sharpen: 0,
  border: 0,
  border_color: "#ffffff",
  background: "#ffffff",
  watermark_text: "",
  watermark_image: "",
  watermark_position: "southeast",
  watermark_opacity: 0.6,
  strip_metadata: false,
  strip_gps: true,
  preserve_animation: true,
  rename_template: "",
};

const GRAVITY = ["northwest", "north", "northeast", "west", "center", "east", "southwest", "south", "southeast"];
const LOSSY = ["jpg", "jpeg", "webp", "avif", "heic", "jp2"];

const convert = defineAction<ConvOpts>({
  id: "image_convert",
  label: "img.convert",
  description: "img.convert.desc",
  icon: <ImageIcon className="size-4" />,
  defaults,
  requires: ["magick"],
  form: (o, set, ctx) => {
    const { t } = ctx;
    const alphaLost = ["jpg", "jpeg", "bmp"].includes(o.format);
    return (
      <div className="flex flex-col gap-4">
        <Grid>
          <Select label={t("audio.format")} value={o.format} onChange={(format) => set({ format })} options={imageFormatOptions(ctx.caps)} />
          {LOSSY.includes(o.format) && <Slider label={t("video.quality")} value={o.quality} min={10} max={100} onChange={(quality) => set({ quality })} />}
        </Grid>
        {alphaLost && (
          <div className="flex items-end gap-3">
            <label className="flex flex-col gap-1 text-xs font-medium text-fg-muted">
              {t("img.background")}
              <input type="color" value={o.background} onChange={(e) => set({ background: e.target.value })} className="h-9 w-16 rounded border border-line bg-surface-2" />
            </label>
            <p className="text-xs text-fg-subtle">{t("img.backgroundHint")}</p>
          </div>
        )}
        <div className="flex flex-col gap-2">
          <span className="text-xs font-medium text-fg-muted">{t("img.resize")}</span>
          <Segmented
            label={t("img.resize")}
            value={o.resize}
            onChange={(resize) => set({ resize })}
            options={[
              { value: "none", label: t("common.original") },
              { value: "max_side", label: t("img.maxSide") },
              { value: "percent", label: "%" },
              { value: "pixels", label: t("img.pixels") },
            ]}
          />
        </div>
        {o.resize === "max_side" && <NumberInput label={t("img.maxSide")} value={o.max_side} onChange={(max_side) => set({ max_side })} min={16} max={20000} suffix="px" />}
        {o.resize === "percent" && <NumberInput label={t("img.percent")} value={o.percent} onChange={(percent) => set({ percent })} min={1} max={1000} suffix="%" />}
        {o.resize === "pixels" && (
          <Grid>
            <NumberInput label={t("common.width")} value={o.width} onChange={(width) => set({ width })} min={1} max={20000} suffix="px" hint={t("img.aspectHint")} />
            <NumberInput label={t("common.height")} value={o.height} onChange={(height) => set({ height })} min={1} max={20000} suffix="px" />
            <Select label={t("video.fit")} value={o.fit} onChange={(fit) => set({ fit })} options={[{ value: "fit", label: t("video.fit.fit") }, { value: "pad", label: t("video.fit.pad") }, { value: "crop", label: t("video.fit.crop") }, { value: "stretch", label: t("video.fit.stretch") }]} />
          </Grid>
        )}
        {LOSSY.includes(o.format) && <NumberInput label={t("img.targetKb")} value={o.target_size_kb} onChange={(target_size_kb) => set({ target_size_kb })} min={5} max={100000} suffix="KB" hint={t("img.targetKbHint")} />}
        <Advanced label={t("img.adjust")}>
          <Grid>
            <Select label={t("edit.rotate")} value={String(o.rotate)} onChange={(v) => set({ rotate: Number(v) })} options={[0, 90, 180, 270].map((v) => ({ value: String(v), label: `${v}°` }))} />
            <Toggle label={t("img.grayscale")} checked={o.grayscale} onChange={(grayscale) => set({ grayscale })} />
            <Toggle label={t("edit.hflip")} checked={o.flop} onChange={(flop) => set({ flop })} />
            <Toggle label={t("edit.vflip")} checked={o.flip} onChange={(flip) => set({ flip })} />
            <Slider label={t("edit.brightness")} value={o.brightness} min={-50} max={50} onChange={(brightness) => set({ brightness })} />
            <Slider label={t("edit.contrast")} value={o.contrast} min={-50} max={50} onChange={(contrast) => set({ contrast })} />
            <Slider label={t("edit.saturation")} value={o.saturation} min={0} max={200} onChange={(saturation) => set({ saturation })} format={(v) => `${v}%`} />
            <Slider label={t("edit.sharpen")} value={o.sharpen} min={0} max={5} step={0.5} onChange={(sharpen) => set({ sharpen })} />
            <NumberInput label={t("img.border")} value={o.border} onChange={(v) => set({ border: v ?? 0 })} min={0} max={500} suffix="px" />
            {o.border > 0 && (
              <label className="flex flex-col gap-1 text-xs font-medium text-fg-muted">
                {t("img.borderColor")}
                <input type="color" value={o.border_color} onChange={(e) => set({ border_color: e.target.value })} className="h-9 w-16 rounded border border-line bg-surface-2" />
              </label>
            )}
          </Grid>
        </Advanced>
        <Advanced label={t("edit.watermark")}>
          <TextInput label={t("edit.wmText")} value={o.watermark_text} onChange={(watermark_text) => set({ watermark_text })} />
          <AuxFile label={t("edit.wmImage")} value={o.watermark_image} onChange={(watermark_image) => set({ watermark_image })} extensions={["png", "jpg", "jpeg", "webp", "svg"]} />
          <Grid>
            <Select label={t("edit.position")} value={o.watermark_position} onChange={(watermark_position) => set({ watermark_position })} options={GRAVITY.map((g) => ({ value: g, label: t(`grav.${g}` as TKey) }))} />
            <Slider label={t("edit.opacity")} value={o.watermark_opacity} min={0.1} max={1} step={0.05} onChange={(watermark_opacity) => set({ watermark_opacity })} format={(v) => `${Math.round(v * 100)}%`} />
          </Grid>
        </Advanced>
        <Advanced label={t("img.metaAndNames")}>
          <Toggle label={t("img.stripAll")} checked={o.strip_metadata} onChange={(strip_metadata) => set({ strip_metadata })} hint={t("img.stripAllHint")} />
          <Toggle label={t("img.stripGps")} checked={o.strip_gps || o.strip_metadata} disabled={o.strip_metadata} onChange={(strip_gps) => set({ strip_gps })} />
          <Toggle label={t("img.animation")} checked={o.preserve_animation} onChange={(preserve_animation) => set({ preserve_animation })} />
          <TextInput label={t("img.rename")} value={o.rename_template} onChange={(rename_template) => set({ rename_template })} placeholder="foto-{n}" hint={t("img.renameHint")} />
        </Advanced>
      </div>
    );
  },
  build: (o, ctx) => {
    if (o.resize === "pixels" && !o.width && !o.height) return err(ctx.t("img.err.size"));
    return {
      kind: "image_convert",
      format: o.format,
      quality: o.quality,
      resize: o.resize,
      width: o.resize === "pixels" ? o.width : null,
      height: o.resize === "pixels" ? o.height : null,
      percent: o.resize === "percent" ? o.percent : null,
      max_side: o.resize === "max_side" ? o.max_side : null,
      fit: o.fit,
      no_upscale: o.no_upscale,
      target_size_kb: LOSSY.includes(o.format) ? o.target_size_kb : null,
      rotate: o.rotate,
      flip: o.flip,
      flop: o.flop,
      grayscale: o.grayscale,
      brightness: o.brightness,
      contrast: o.contrast,
      saturation: o.saturation,
      sharpen: o.sharpen,
      border: o.border,
      border_color: o.border_color,
      background: o.background,
      watermark_text: o.watermark_text.trim() || null,
      watermark_image: o.watermark_image || null,
      watermark_position: o.watermark_position,
      watermark_opacity: o.watermark_opacity,
      strip_metadata: o.strip_metadata,
      strip_gps: o.strip_gps,
      preserve_animation: o.preserve_animation,
      rename_template: o.rename_template.trim(),
    };
  },
  fromSpec: (spec, d) => {
    const s = spec as unknown as Record<string, unknown>;
    const o = { ...d } as unknown as Record<string, unknown>;
    for (const k of Object.keys(d)) if (s[k] !== undefined && s[k] !== null) o[k] = s[k];
    return o as unknown as ConvOpts;
  },
});

const icon = defineAction<{ sizes: Record<number, boolean> }>({
  id: "image_icon",
  label: "img.icon",
  description: "img.icon.desc",
  icon: <Shapes className="size-4" />,
  defaults: { sizes: { 16: true, 32: true, 48: true, 64: true, 128: true, 256: true } },
  maxFiles: 1,
  requires: ["magick"],
  form: (o, set) => (
    <Grid cols={3}>
      {[16, 24, 32, 48, 64, 128, 256].map((s) => (
        <Toggle key={s} label={`${s}×${s}`} checked={!!o.sizes[s]} onChange={(v) => set({ sizes: { ...o.sizes, [s]: v } })} />
      ))}
    </Grid>
  ),
  build: (o, ctx) => {
    const sizes = Object.entries(o.sizes).filter(([, v]) => v).map(([k]) => Number(k));
    return sizes.length ? { kind: "image_icon", sizes } : err(ctx.t("img.err.icon"));
  },
});

const montage = defineAction<{ columns: number; tile_size: number; spacing: number; background: string; format: string }>({
  id: "image_montage",
  label: "img.montage",
  description: "img.montage.desc",
  icon: <Grid3x3 className="size-4" />,
  defaults: { columns: 4, tile_size: 256, spacing: 8, background: "#ffffff", format: "jpg" },
  minFiles: 2,
  orderable: true,
  requires: ["magick"],
  form: (o, set, ctx) => (
    <Grid>
      <NumberInput label={ctx.t("frames.cols")} value={o.columns} onChange={(v) => set({ columns: v ?? 4 })} min={1} max={20} />
      <NumberInput label={ctx.t("img.tile")} value={o.tile_size} onChange={(v) => set({ tile_size: v ?? 256 })} min={32} max={2048} suffix="px" />
      <NumberInput label={ctx.t("img.spacing")} value={o.spacing} onChange={(v) => set({ spacing: v ?? 0 })} min={0} max={200} suffix="px" />
      <Select label={ctx.t("audio.format")} value={o.format} onChange={(format) => set({ format })} options={["jpg", "png", "webp"].map((v) => ({ value: v, label: v.toUpperCase() }))} />
    </Grid>
  ),
  build: (o) => ({ kind: "image_montage", ...o }),
});

const toPdf = defineAction<{ page_size: string; margin_mm: number; quality: number }>({
  id: "images_to_pdf",
  label: "img.toPdf",
  description: "img.toPdf.desc",
  icon: <FileImage className="size-4" />,
  defaults: { page_size: "a4", margin_mm: 10, quality: 90 },
  orderable: true,
  requires: ["magick"],
  form: (o, set, ctx) => (
    <Grid>
      <Select label={ctx.t("img.pageSize")} value={o.page_size} onChange={(page_size) => set({ page_size })} options={[{ value: "a4", label: "A4" }, { value: "letter", label: "Carta / Letter" }, { value: "fit", label: ctx.t("img.pageFit") }]} />
      <NumberInput label={ctx.t("img.margin")} value={o.margin_mm} onChange={(v) => set({ margin_mm: v ?? 0 })} min={0} max={50} suffix="mm" />
      <Slider label={ctx.t("video.quality")} value={o.quality} min={30} max={100} onChange={(quality) => set({ quality })} />
    </Grid>
  ),
  build: (o) => ({ kind: "images_to_pdf", ...o }),
});

export const IMAGE_ACTIONS: AnyAction[] = [convert, icon, montage, toPdf];

export function ImagesPage() {
  const { t } = useI18n();
  return <OperationPage module="images" presetCategory="image" title={t("nav.images")} subtitle={t("img.subtitle")} icon={<ImageDown className="size-5" />} actions={IMAGE_ACTIONS} accept={isImage} extensions={IMAGE_EXTS} />;
}
