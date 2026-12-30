// Fala → texto (whisper.cpp local). A mesma ação aparece em Vídeo e Áudio.
import { useEffect, useState } from "react";
import { FileText } from "lucide-react";
import { defineAction, err } from "../components/operation";
import { Notice, Select, Toggle } from "../components/ui";
import { useI18n, type TKey } from "../i18n";
import { api, isTauri } from "../lib/api";
import { formatBytes } from "../lib/format";
import type { TranscribeModel } from "../types/api";
import { Grid, isAudioOrVideo } from "./shared";

// Tamanhos usados até o backend responder (e fora do Tauri).
const MODELS: TranscribeModel[] = [
  { id: "base", size: 147951465, installed: false },
  { id: "small", size: 487601967, installed: false },
  { id: "large-v3-turbo-q5", size: 574041195, installed: false },
  { id: "large-v3-turbo", size: 1624555275, installed: false },
];
const LANGS = ["pt", "auto", "en", "es", "fr", "it", "de", "ja", "zh"];

export interface TranscribeOpts {
  model: string;
  language: string;
  txt: boolean;
  srt: boolean;
  vtt: boolean;
}

function ModelSelect({ value, onChange }: { value: string; onChange: (v: string) => void }) {
  const { t } = useI18n();
  const [models, setModels] = useState(MODELS);
  useEffect(() => {
    if (!isTauri()) return;
    let alive = true;
    api.transcribeModels().then((m) => alive && setModels(m)).catch(() => {});
    return () => {
      alive = false;
    };
  }, []);
  const current = models.find((m) => m.id === value);
  return (
    <>
      <Select
        label={t("transcribe.model")}
        value={value}
        onChange={onChange}
        options={models.map((m) => ({
          value: m.id,
          label: `${t(`transcribe.model.${m.id}` as TKey)} · ${formatBytes(m.size)}${m.installed ? ` · ${t("transcribe.installed")}` : ""}`,
        }))}
      />
      {current && !current.installed && <Notice>{t("transcribe.willDownload", { size: formatBytes(current.size) })}</Notice>}
    </>
  );
}

export const transcribe = defineAction<TranscribeOpts>({
  id: "transcribe",
  label: "transcribe.title",
  description: "transcribe.desc",
  icon: <FileText className="size-4" />,
  defaults: { model: "small", language: "pt", txt: true, srt: true, vtt: false },
  accept: isAudioOrVideo,
  requires: ["ffmpeg", "whisper"],
  form: (o, set, ctx) => (
    <div className="flex flex-col gap-3">
      <ModelSelect value={o.model} onChange={(model) => set({ model })} />
      <Select label={ctx.t("transcribe.language")} value={o.language} onChange={(language) => set({ language })} options={LANGS.map((l) => ({ value: l, label: ctx.t(`transcribe.lang.${l}` as TKey) }))} />
      <span className="text-xs font-medium text-fg-muted">{ctx.t("transcribe.formats")}</span>
      <Grid cols={3}>
        <Toggle label="TXT" checked={o.txt} onChange={(txt) => set({ txt })} hint={ctx.t("transcribe.txtHint")} />
        <Toggle label="SRT" checked={o.srt} onChange={(srt) => set({ srt })} hint={ctx.t("transcribe.srtHint")} />
        <Toggle label="VTT" checked={o.vtt} onChange={(vtt) => set({ vtt })} hint={ctx.t("transcribe.vttHint")} />
      </Grid>
      <p className="text-xs text-fg-subtle">{ctx.t("transcribe.privacy")}</p>
    </div>
  ),
  build: (o, ctx) => {
    const formats = (["txt", "srt", "vtt"] as const).filter((f) => o[f]);
    return formats.length ? { kind: "transcribe", model: o.model, language: o.language, formats } : err(ctx.t("transcribe.err"));
  },
  fromSpec: (spec, d) => {
    const s = spec as unknown as { model?: string; language?: string; formats?: string[] };
    const f = s.formats ?? ["txt", "srt"];
    return { model: s.model ?? d.model, language: s.language ?? d.language, txt: f.includes("txt"), srt: f.includes("srt"), vtt: f.includes("vtt") };
  },
});
