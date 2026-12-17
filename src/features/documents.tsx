import {
  Combine,
  FileArchive,
  FileCog,
  FileImage,
  FileLock2,
  FileOutput,
  FileScan,
  FileText,
  FileType2,
  Hash,
  LockOpen,
  RotateCw,
  Scissors,
  Stamp,
  Trash,
  FileSearch,
  Info,
} from "lucide-react";
import type { ReactNode } from "react";
import { validateRanges } from "../lib/format";
import { useI18n, type TKey } from "../i18n";
import { defineAction, err, OperationPage, type AnyAction, type FormCtx } from "../components/operation";
import { Notice, NumberInput, Segmented, Select, Slider, TextInput, Toggle } from "../components/ui";
import type { FileEntry, OperationSpec } from "../types/api";
import { DOC_EXTS, Grid, IMAGE_EXTS, isImage, isOffice, isPdf } from "./shared";

const FAMILIES: Record<string, string[]> = {
  writer: ["doc", "docx", "odt", "rtf", "txt", "html", "htm"],
  calc: ["xls", "xlsx", "ods", "csv"],
  impress: ["ppt", "pptx", "odp"],
  pdf: ["pdf"],
};
const TARGETS: Record<string, string[]> = {
  writer: ["pdf", "docx", "odt", "rtf", "txt", "html", "doc"],
  calc: ["pdf", "xlsx", "ods", "csv", "html", "xls"],
  impress: ["pdf", "pptx", "odp", "ppt"],
  // PDF → outros formatos: encaminhado aos motores de PDF (resultado aproximado nos editáveis).
  pdf: ["docx", "odt", "xlsx", "ods", "csv", "txt", "html", "png", "jpg"],
};
/** Destinos de PDF que reconstroem documento editável a partir do PDF (aproximado). */
const PDF_EDITABLE = ["docx", "odt", "xlsx", "ods", "csv"];
export function familyOf(ext: string): string | null {
  return Object.entries(FAMILIES).find(([, l]) => l.includes(ext))?.[0] ?? null;
}
/** Formatos de destino comuns a todos os arquivos selecionados (exclui o próprio formato de cada um). */
export function officeTargets(files: FileEntry[]): string[] {
  if (!files.length) return TARGETS.writer!;
  let common: string[] | null = null;
  for (const f of files) {
    const fam = familyOf(f.ext);
    const list = fam ? TARGETS[fam]!.filter((x) => x !== f.ext) : [];
    common = common === null ? list : common.filter((x) => list.includes(x));
  }
  return common ?? [];
}

const pages = (ctx: FormCtx) => (ctx.files.length === 1 ? (ctx.files[0]?.pages ?? undefined) : undefined);
function rangeError(r: string, ctx: FormCtx, required: boolean): string | null {
  if (!r.trim()) return required ? ctx.t("pdf.err.ranges") : null;
  const bad = validateRanges(r, pages(ctx));
  return bad ? ctx.t("pdf.err.range", { part: bad }) : null;
}
function RangesField({ value, onChange, ctx, hint }: { value: string; onChange: (v: string) => void; ctx: FormCtx; hint?: string }) {
  const p = pages(ctx);
  const e = value.trim() ? rangeError(value, ctx, false) : null;
  return <TextInput label={ctx.t("pdf.ranges")} value={value} onChange={onChange} placeholder="1-3,5,8-z" error={e ?? undefined} hint={hint ?? (p ? ctx.t("pdf.rangesHintN", { n: p }) : ctx.t("pdf.rangesHint"))} />;
}

const office = defineAction<{ format: string }>({
  id: "office_convert",
  label: "doc.office",
  description: "doc.office.desc",
  icon: <FileType2 className="size-4" />,
  defaults: { format: "pdf" },
  accept: (f) => isOffice(f) || isPdf(f),
  requires: ["libreoffice"],
  form: (o, set, ctx) => {
    const targets = officeTargets(ctx.files);
    const allPdf = ctx.files.length > 0 && ctx.files.every(isPdf);
    const chosen = targets.includes(o.format) ? o.format : (targets[0] ?? "pdf");
    return (
      <div className="flex flex-col gap-3">
        <Select label={ctx.t("doc.target")} value={chosen} onChange={(format) => set({ format })} options={targets.map((v) => ({ value: v, label: v.toUpperCase() }))} />
        {targets.length === 0 && ctx.files.length > 0 && <Notice tone="warning">{ctx.t("doc.mixed")}</Notice>}
        {allPdf && PDF_EDITABLE.includes(chosen) && <Notice tone="warning">{ctx.t("pdf.toOfficeWarn")}</Notice>}
        {allPdf && (chosen === "png" || chosen === "jpg") && <p className="text-xs text-fg-subtle">{ctx.t("doc.pdfImagesNote")}</p>}
        {!allPdf && <p className="text-xs text-fg-subtle">{ctx.t("doc.fidelity")}</p>}
      </div>
    );
  },
  build: (o, ctx) => {
    const pdfs = ctx.files.filter(isPdf).length;
    if (pdfs > 0 && pdfs < ctx.files.length) return err(ctx.t("doc.mixedPdf"));
    const targets = officeTargets(ctx.files);
    const f = targets.includes(o.format) ? o.format : targets[0];
    if (!f) return err(ctx.t("doc.mixed"));
    if (pdfs > 0) return pdfConvertSpec(f);
    return { kind: "office_convert", format: f };
  },
});

/** PDF → formato escolhido, usando a operação de PDF adequada. */
export function pdfConvertSpec(format: string): OperationSpec {
  if (PDF_EDITABLE.includes(format)) return { kind: "pdf_to_office", format };
  if (format === "txt") return { kind: "pdf_to_text" };
  if (format === "html") return { kind: "pdf_to_html" };
  return { kind: "pdf_to_images", format, dpi: 150, ranges: "" };
}

const merge = defineAction<Record<string, never>>({
  id: "pdf_merge",
  label: "pdf.merge",
  description: "pdf.merge.desc",
  icon: <Combine className="size-4" />,
  defaults: {},
  minFiles: 2,
  orderable: true,
  accept: isPdf,
  requires: ["qpdf"],
  form: (_o, _s, ctx) => <p className="text-xs text-fg-subtle">{ctx.t("merge.order")}</p>,
  build: () => ({ kind: "pdf_merge" }),
});

const split = defineAction<{ mode: "every" | "ranges"; every: number | null; ranges: string }>({
  id: "pdf_split",
  label: "pdf.split",
  description: "pdf.split.desc",
  icon: <Scissors className="size-4" />,
  defaults: { mode: "every", every: 1, ranges: "" },
  accept: isPdf,
  requires: ["qpdf"],
  form: (o, set, ctx) => (
    <div className="flex flex-col gap-3">
      <Segmented label={ctx.t("split.mode")} value={o.mode} onChange={(mode) => set({ mode })} options={[{ value: "every", label: ctx.t("pdf.everyN") }, { value: "ranges", label: ctx.t("pdf.byRanges") }]} />
      {o.mode === "every" ? (
        <NumberInput label={ctx.t("pdf.pagesPerFile")} value={o.every} onChange={(every) => set({ every })} min={1} max={10000} />
      ) : (
        <RangesField value={o.ranges} onChange={(ranges) => set({ ranges })} ctx={ctx} hint={ctx.t("pdf.rangesSplitHint")} />
      )}
    </div>
  ),
  build: (o, ctx) => {
    if (o.mode === "ranges") {
      const e = rangeError(o.ranges, ctx, true);
      return e ? err(e) : { kind: "pdf_split", ranges: o.ranges };
    }
    return o.every && o.every > 0 ? { kind: "pdf_split", ranges: "", every: o.every } : err(ctx.t("split.err"));
  },
});

const pagesAction = (id: "pdf_extract_pages" | "pdf_delete_pages", label: "pdf.extract" | "pdf.delete", desc: "pdf.extract.desc" | "pdf.delete.desc", icon: ReactNode) =>
  defineAction<{ ranges: string }>({
    id,
    label,
    description: desc,
    icon,
    defaults: { ranges: "" },
    accept: isPdf,
    requires: ["qpdf"],
    form: (o, set, ctx) => <RangesField value={o.ranges} onChange={(ranges) => set({ ranges })} ctx={ctx} />,
    build: (o, ctx) => {
      const e = rangeError(o.ranges, ctx, true);
      return e ? err(e) : { kind: id, ranges: o.ranges };
    },
  });

const rotate = defineAction<{ angle: number; ranges: string }>({
  id: "pdf_rotate",
  label: "pdf.rotate",
  description: "pdf.rotate.desc",
  icon: <RotateCw className="size-4" />,
  defaults: { angle: 90, ranges: "" },
  accept: isPdf,
  requires: ["qpdf"],
  form: (o, set, ctx) => (
    <Grid>
      <Select label={ctx.t("edit.rotate")} value={String(o.angle)} onChange={(v) => set({ angle: Number(v) })} options={[{ value: "90", label: ctx.t("pdf.rot90") }, { value: "180", label: "180°" }, { value: "270", label: ctx.t("pdf.rot270") }]} />
      <RangesField value={o.ranges} onChange={(ranges) => set({ ranges })} ctx={ctx} hint={ctx.t("pdf.allPagesHint")} />
    </Grid>
  ),
  build: (o, ctx) => {
    const e = rangeError(o.ranges, ctx, false);
    return e ? err(e) : { kind: "pdf_rotate", angle: o.angle, ranges: o.ranges };
  },
});

const toImages = defineAction<{ format: string; dpi: number; ranges: string }>({
  id: "pdf_to_images",
  label: "pdf.toImages",
  description: "pdf.toImages.desc",
  icon: <FileImage className="size-4" />,
  defaults: { format: "png", dpi: 150, ranges: "" },
  accept: isPdf,
  requires: ["poppler"],
  form: (o, set, ctx) => (
    <Grid>
      <Select label={ctx.t("audio.format")} value={o.format} onChange={(format) => set({ format })} options={[{ value: "png", label: "PNG" }, { value: "jpg", label: "JPEG" }, { value: "tiff", label: "TIFF" }]} />
      <Select label={ctx.t("pdf.dpi")} value={String(o.dpi)} onChange={(v) => set({ dpi: Number(v) })} options={[72, 100, 150, 200, 300, 600].map((v) => ({ value: String(v), label: `${v} DPI` }))} />
      <RangesField value={o.ranges} onChange={(ranges) => set({ ranges })} ctx={ctx} hint={ctx.t("pdf.allPagesHint")} />
    </Grid>
  ),
  build: (o, ctx) => {
    const e = rangeError(o.ranges, ctx, false);
    return e ? err(e) : { kind: "pdf_to_images", ...o };
  },
});

const simple = (id: "pdf_to_text" | "pdf_to_html" | "pdf_extract_images", label: "pdf.toText" | "pdf.toHtml" | "pdf.extractImages", desc: "pdf.toText.desc" | "pdf.toHtml.desc" | "pdf.extractImages.desc", icon: ReactNode) =>
  defineAction<Record<string, never>>({ id, label, description: desc, icon, defaults: {}, accept: isPdf, requires: ["poppler"], build: () => ({ kind: id }) });

const toOffice = defineAction<{ format: string }>({
  id: "pdf_to_office",
  label: "pdf.toOffice",
  description: "pdf.toOffice.desc",
  icon: <FileOutput className="size-4" />,
  defaults: { format: "docx" },
  accept: isPdf,
  requires: ["poppler"],
  form: (o, set, ctx) => (
    <div className="flex flex-col gap-3">
      <Select label={ctx.t("doc.target")} value={o.format} onChange={(format) => set({ format })} options={["docx", "odt", "xlsx", "ods", "csv"].map((v) => ({ value: v, label: v.toUpperCase() }))} />
      <Notice tone="warning">{ctx.t("pdf.toOfficeWarn")}</Notice>
    </div>
  ),
  build: (o) => ({ kind: "pdf_to_office", format: o.format }),
});

const compress = defineAction<{ preset: string }>({
  id: "pdf_compress",
  label: "pdf.compress",
  description: "pdf.compress.desc",
  icon: <FileArchive className="size-4" />,
  defaults: { preset: "ebook" },
  accept: isPdf,
  requires: ["qpdf"],
  form: (o, set, ctx) => (
    <Select
      label={ctx.t("pdf.level")}
      value={o.preset}
      onChange={(preset) => set({ preset })}
      options={[
        { value: "screen", label: ctx.t("pdf.level.screen") },
        { value: "ebook", label: ctx.t("pdf.level.ebook") },
        { value: "printer", label: ctx.t("pdf.level.printer") },
        { value: "prepress", label: ctx.t("pdf.level.prepress") },
        { value: "lossless", label: ctx.t("pdf.level.lossless") },
      ]}
      hint={ctx.t("pdf.levelHint")}
    />
  ),
  build: (o) => ({ kind: "pdf_compress", preset: o.preset }),
});

const protect = defineAction<Record<string, never>>({
  id: "pdf_protect",
  label: "pdf.protect",
  description: "pdf.protect.desc",
  icon: <FileLock2 className="size-4" />,
  defaults: {},
  accept: isPdf,
  requires: ["qpdf"],
  secret: "set",
  form: (_o, _s, ctx) => <Notice>{ctx.t("pdf.protectHint")}</Notice>,
  build: () => ({ kind: "pdf_protect" }),
});

const unlock = defineAction<Record<string, never>>({
  id: "pdf_unlock",
  label: "pdf.unlock",
  description: "pdf.unlock.desc",
  icon: <LockOpen className="size-4" />,
  defaults: {},
  accept: isPdf,
  requires: ["qpdf"],
  secret: "enter",
  form: (_o, _s, ctx) => <Notice>{ctx.t("pdf.unlockHint")}</Notice>,
  build: () => ({ kind: "pdf_unlock" }),
});

const watermark = defineAction<{ text: string; font_size: number; opacity: number; diagonal: boolean }>({
  id: "pdf_watermark",
  label: "pdf.watermark",
  description: "pdf.watermark.desc",
  icon: <Stamp className="size-4" />,
  defaults: { text: "CONFIDENCIAL", font_size: 48, opacity: 0.25, diagonal: true },
  accept: isPdf,
  requires: ["qpdf"],
  form: (o, set, ctx) => (
    <div className="flex flex-col gap-3">
      <TextInput label={ctx.t("edit.wmText")} value={o.text} onChange={(text) => set({ text })} hint={ctx.t("pdf.latin1")} />
      <Grid>
        <NumberInput label={ctx.t("subs.fontSize")} value={o.font_size} onChange={(v) => set({ font_size: v ?? 48 })} min={6} max={200} />
        <Slider label={ctx.t("edit.opacity")} value={o.opacity} min={0.05} max={1} step={0.05} onChange={(opacity) => set({ opacity })} format={(v) => `${Math.round(v * 100)}%`} />
        <Toggle label={ctx.t("pdf.diagonal")} checked={o.diagonal} onChange={(diagonal) => set({ diagonal })} />
      </Grid>
    </div>
  ),
  build: (o, ctx) => (o.text.trim() ? { kind: "pdf_watermark", ...o } : err(ctx.t("pdf.err.wm"))),
});

const numbers = defineAction<{ template: string; position: string; font_size: number; start_at: number }>({
  id: "pdf_page_numbers",
  label: "pdf.numbers",
  description: "pdf.numbers.desc",
  icon: <Hash className="size-4" />,
  defaults: { template: "{n} / {total}", position: "bottom_center", font_size: 10, start_at: 1 },
  accept: isPdf,
  requires: ["qpdf"],
  form: (o, set, ctx) => (
    <Grid>
      <TextInput label={ctx.t("pdf.template")} value={o.template} onChange={(template) => set({ template })} hint={ctx.t("pdf.templateHint")} />
      <Select label={ctx.t("edit.position")} value={o.position} onChange={(position) => set({ position })} options={["bottom_center", "bottom_right", "bottom_left", "top_center", "top_right", "top_left"].map((p) => ({ value: p, label: ctx.t(`pos.${p}` as TKey) }))} />
      <NumberInput label={ctx.t("subs.fontSize")} value={o.font_size} onChange={(v) => set({ font_size: v ?? 10 })} min={6} max={48} />
      <NumberInput label={ctx.t("pdf.startAt")} value={o.start_at} onChange={(v) => set({ start_at: v ?? 1 })} min={0} max={100000} />
    </Grid>
  ),
  build: (o, ctx) => (o.template.includes("{n}") ? { kind: "pdf_page_numbers", ...o } : err(ctx.t("pdf.err.template"))),
});

const metadata = defineAction<{ title: string; author: string; subject: string; keywords: string; clear: boolean }>({
  id: "pdf_metadata",
  label: "pdf.metadata",
  description: "pdf.metadata.desc",
  icon: <Info className="size-4" />,
  defaults: { title: "", author: "", subject: "", keywords: "", clear: false },
  accept: isPdf,
  requires: ["exiftool"],
  form: (o, set, ctx) => (
    <div className="flex flex-col gap-3">
      <Grid>
        <TextInput label={ctx.t("tags.title")} value={o.title} onChange={(title) => set({ title })} />
        <TextInput label={ctx.t("pdf.author")} value={o.author} onChange={(author) => set({ author })} />
        <TextInput label={ctx.t("pdf.subject")} value={o.subject} onChange={(subject) => set({ subject })} />
        <TextInput label={ctx.t("pdf.keywords")} value={o.keywords} onChange={(keywords) => set({ keywords })} />
      </Grid>
      <Toggle label={ctx.t("pdf.clearMeta")} checked={o.clear} onChange={(clear) => set({ clear })} hint={ctx.t("pdf.clearMetaHint")} />
    </div>
  ),
  build: (o) => {
    const v = (s: string) => (s.trim() ? s.trim() : null);
    return { kind: "pdf_metadata", title: v(o.title), author: v(o.author), subject: v(o.subject), keywords: v(o.keywords), clear: o.clear };
  },
});

const ocr = defineAction<{ langs: Record<string, boolean>; output: string; dpi: number }>({
  id: "ocr",
  label: "pdf.ocr",
  description: "pdf.ocr.desc",
  icon: <FileScan className="size-4" />,
  defaults: { langs: { por: true, eng: true }, output: "pdf", dpi: 300 },
  accept: (f) => isPdf(f) || isImage(f),
  requires: ["tesseract"],
  form: (o, set, ctx) => {
    const installed = (ctx.caps?.tesseract_languages ?? ["por", "eng"]).filter((l) => l !== "osd");
    return (
      <div className="flex flex-col gap-3">
        <span className="text-xs font-medium text-fg-muted">{ctx.t("ocr.langs")}</span>
        <Grid cols={4}>
          {installed.map((l) => (
            <Toggle key={l} label={l} checked={!!o.langs[l]} onChange={(v) => set({ langs: { ...o.langs, [l]: v } })} />
          ))}
        </Grid>
        <p className="text-xs text-fg-subtle">{ctx.t("ocr.langsHint")}</p>
        <Grid>
          <Select label={ctx.t("ocr.output")} value={o.output} onChange={(output) => set({ output })} options={[{ value: "pdf", label: ctx.t("ocr.pdf") }, { value: "txt", label: ctx.t("ocr.txt") }]} />
          <Select label={ctx.t("pdf.dpi")} value={String(o.dpi)} onChange={(v) => set({ dpi: Number(v) })} options={[200, 300, 400].map((v) => ({ value: String(v), label: `${v} DPI` }))} />
        </Grid>
      </div>
    );
  },
  build: (o, ctx) => {
    const installed = ctx.caps?.tesseract_languages;
    const l = Object.entries(o.langs).filter(([k, v]) => v && (!installed || installed.includes(k))).map(([k]) => k);
    return l.length ? { kind: "ocr", languages: l.join("+"), output: o.output, dpi: o.dpi } : err(ctx.t("ocr.err"));
  },
  fromSpec: (spec, d) => {
    const s = spec as unknown as { languages?: string; output?: string; dpi?: number };
    return { langs: Object.fromEntries((s.languages ?? "por+eng").split("+").map((x) => [x, true])), output: s.output ?? d.output, dpi: s.dpi ?? d.dpi };
  },
});

export const DOC_ACTIONS: AnyAction[] = [
  office,
  compress,
  merge,
  split,
  pagesAction("pdf_extract_pages", "pdf.extract", "pdf.extract.desc", <FileSearch className="size-4" />),
  pagesAction("pdf_delete_pages", "pdf.delete", "pdf.delete.desc", <Trash className="size-4" />),
  rotate,
  toImages,
  simple("pdf_to_text", "pdf.toText", "pdf.toText.desc", <FileText className="size-4" />),
  toOffice,
  ocr,
  protect,
  unlock,
  watermark,
  numbers,
  metadata,
  simple("pdf_to_html", "pdf.toHtml", "pdf.toHtml.desc", <FileCog className="size-4" />),
  simple("pdf_extract_images", "pdf.extractImages", "pdf.extractImages.desc", <FileImage className="size-4" />),
];

export function DocumentsPage() {
  const { t } = useI18n();
  return (
    <OperationPage
      module="documents"
      presetCategory={["document", "pdf"]}
      title={t("nav.documents")}
      subtitle={t("doc.subtitle")}
      icon={<FileText className="size-5" />}
      actions={DOC_ACTIONS}
      accept={(f) => isPdf(f) || isOffice(f) || isImage(f)}
      extensions={[...DOC_EXTS, ...IMAGE_EXTS]}
    />
  );
}
