import { useCallback, useEffect, useRef, useState } from "react";
import { Circle, FolderOpen, Mic, Monitor, Pause, Play, Square, Video } from "lucide-react";
import { api, isTauri } from "../lib/api";
import { formatBytes, formatDuration } from "../lib/format";
import { useI18n } from "../i18n";
import { useApp } from "../stores/app";
import { Badge, Button, Card, Notice, NumberInput, Select, Slider, Toggle } from "../components/ui";
import type { AudioSource, RecordOptions, RecorderStatus } from "../types/api";
import { Grid } from "./shared";

/** Medidor de nível do microfone (amostra curta via backend). */
function MicLevel({ source }: { source: string }) {
  const { t } = useI18n();
  const [level, setLevel] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);
  const test = async () => {
    setBusy(true);
    try {
      const [mean] = await api.audioLevel(source);
      setLevel(mean);
    } catch {
      setLevel(null);
    } finally {
      setBusy(false);
    }
  };
  const pct = level === null ? 0 : Math.max(0, Math.min(100, ((level + 60) / 60) * 100));
  return (
    <div className="flex items-center gap-3">
      <Button busy={busy} icon={<Mic className="size-4" />} onClick={test}>
        {t("rec.testMic")}
      </Button>
      <div className="h-2 flex-1 overflow-hidden rounded bg-surface-3" role="meter" aria-label={t("rec.level")} aria-valuemin={-60} aria-valuemax={0} aria-valuenow={level ?? -60}>
        <div className={`h-full ${pct > 90 ? "bg-danger" : "bg-success"}`} style={{ width: `${pct}%` }} />
      </div>
      <span className="w-20 text-right text-xs tabular-nums text-fg-subtle">{level === null ? "—" : `${level.toFixed(1)} dB`}</span>
    </div>
  );
}

export function RecorderPage() {
  const { t, locale } = useI18n();
  const { caps, fail, toast, refreshJobs } = useApp();
  const [status, setStatus] = useState<RecorderStatus | null>(null);
  const [sources, setSources] = useState<AudioSource[]>([]);
  const [opts, setOpts] = useState<RecordOptions>({ source: "screen", region: null, fps: 30, quality: 70, mic: null, system_audio: false, system_source: null, container: "mkv", max_seconds: null, output_dir: null, show_cursor: true });
  const [busy, setBusy] = useState(false);
  const timer = useRef<number | null>(null);
  const set = (p: Partial<RecordOptions>) => setOpts((o) => ({ ...o, ...p }));
  const rc = caps?.recorder;
  const wayland = !!caps?.session.wayland;
  const supported = wayland ? !!(rc?.portal_screencast && rc.gst_pipewiresrc) : !!rc?.x11_capture;

  const poll = useCallback(async () => {
    try {
      setStatus(await api.recordingStatus());
    } catch {
      /* ignora */
    }
  }, []);
  useEffect(() => {
    if (!isTauri()) return;
    void poll();
    api.audioSources().then(setSources).catch(() => setSources([]));
    timer.current = window.setInterval(poll, 1000);
    return () => {
      if (timer.current) window.clearInterval(timer.current);
    };
  }, [poll]);

  const state = status?.state ?? "idle";
  const run = async (f: () => Promise<unknown>) => {
    setBusy(true);
    try {
      await f();
      await poll();
    } catch (e) {
      fail(e);
    } finally {
      setBusy(false);
    }
  };
  const stop = () =>
    run(async () => {
      const path = await api.stopRecording();
      await refreshJobs();
      toast({ kind: "success", title: t("rec.saved"), detail: path.split("/").pop(), action: { label: t("common.open"), run: () => void api.openOutput(path, true) } });
    });

  const mics = sources.filter((s) => !s.monitor);
  const outputs = sources.filter((s) => s.monitor);
  const canSystem = outputs.length > 0 || !!rc?.pulse_audio;
  return (
    <div className="flex flex-col gap-4">
      <header className="flex items-start gap-3">
        <div className="rounded-xl bg-accent/15 p-2.5 text-accent">
          <Video className="size-5" />
        </div>
        <div>
          <h1 className="text-xl font-semibold">{t("nav.recorder")}</h1>
          <p className="text-sm text-fg-muted">{t("rec.subtitle")}</p>
        </div>
      </header>

      {caps?.ready && !supported && (
        <Notice tone="warning" title={t("rec.unsupported")}>
          {rc?.reason ?? (wayland ? t("rec.needPortal") : t("rec.needX11"))}
        </Notice>
      )}

      <div className="grid gap-4 xl:grid-cols-[1fr_1fr]">
        <Card title={t("rec.options")}>
          <fieldset disabled={state !== "idle"} className="flex flex-col gap-4">
            <Notice>{wayland ? t("rec.waylandHint") : t("rec.x11Hint")}</Notice>
            <Grid>
              <Select label={t("rec.fps")} value={String(opts.fps)} onChange={(v) => set({ fps: Number(v) })} options={[15, 24, 30, 60].map((v) => ({ value: String(v), label: `${v} fps` }))} />
              <Select label={t("video.container")} value={opts.container} onChange={(container) => set({ container })} options={[{ value: "mkv", label: t("rec.mkv") }, { value: "mp4", label: "MP4" }]} />
            </Grid>
            <Slider label={t("video.quality")} value={opts.quality} min={30} max={100} onChange={(quality) => set({ quality })} />
            <Select label={t("rec.mic")} value={opts.mic ?? ""} onChange={(v) => set({ mic: v || null })} options={[{ value: "", label: t("rec.noMic") }, ...mics.map((m) => ({ value: m.name, label: m.description }))]} />
            {opts.mic && <MicLevel source={opts.mic} />}
            <Toggle label={t("rec.systemAudio")} checked={opts.system_audio} onChange={(system_audio) => set({ system_audio })} disabled={!canSystem} hint={canSystem ? undefined : t("rec.noPulse")} />
            {opts.system_audio && (
              <Select
                label={t("rec.systemSource")}
                value={opts.system_source ?? "all"}
                onChange={(v) => set({ system_source: v === "all" ? null : v })}
                options={[{ value: "all", label: t("rec.allOutputs") }, ...outputs.map((m) => ({ value: m.name, label: m.description.replace(/^Monitor of /, "") }))]}
                hint={t("rec.allOutputsHint")}
              />
            )}
            {!wayland && <Toggle label={t("rec.cursor")} checked={opts.show_cursor} onChange={(show_cursor) => set({ show_cursor })} />}
            <NumberInput label={t("rec.limit")} value={opts.max_seconds ? opts.max_seconds / 60 : null} onChange={(v) => set({ max_seconds: v ? Math.round(v * 60) : null })} min={1} max={600} suffix="min" placeholder={t("rec.noLimit")} />
          </fieldset>
        </Card>

        <Card title={t("rec.control")}>
          <div className="flex flex-col items-center gap-4 py-4">
            <div className="flex items-center gap-2">
              {state === "recording" && (
                <Badge tone="danger">
                  <Circle className="size-2.5 animate-pulse fill-current" aria-hidden /> {t("rec.recording")}
                </Badge>
              )}
              {state === "paused" && <Badge tone="warning">{t("rec.paused")}</Badge>}
              {state === "finishing" && <Badge tone="accent">{t("rec.finishing")}</Badge>}
              {state === "idle" && <Badge>{t("rec.idle")}</Badge>}
            </div>
            <p className="font-mono text-5xl tabular-nums text-fg" aria-live="off">
              {formatDuration(status?.elapsed ?? 0)}
            </p>
            {status?.free_bytes !== undefined && status.free_bytes !== null && <p className="text-xs text-fg-subtle">{t("rec.free", { size: formatBytes(status.free_bytes, locale) })}</p>}
            <div className="flex gap-2">
              {state === "idle" && (
                <Button variant="primary" busy={busy} disabled={!supported && !!caps?.ready} icon={<Monitor className="size-4" />} onClick={() => run(() => api.startRecording(opts))}>
                  {t("rec.start")}
                </Button>
              )}
              {state === "recording" && (
                <Button busy={busy} icon={<Pause className="size-4" />} onClick={() => run(() => api.pauseRecording())}>
                  {t("common.pause")}
                </Button>
              )}
              {state === "paused" && (
                <Button busy={busy} icon={<Play className="size-4" />} onClick={() => run(() => api.resumeRecording())}>
                  {t("common.resume")}
                </Button>
              )}
              {(state === "recording" || state === "paused") && (
                <Button variant="danger" busy={busy} icon={<Square className="size-4" />} onClick={stop}>
                  {t("rec.stop")}
                </Button>
              )}
            </div>
            {status?.limit_reached && <Notice tone="warning">{t("rec.limitReached")}</Notice>}
            {status?.error && <Notice tone="danger">{status.error}</Notice>}
            {status?.last_output && state === "idle" && (
              <Button variant="ghost" icon={<FolderOpen className="size-4" />} onClick={() => api.openOutput(status.last_output!, true).catch(fail)}>
                {t("rec.showLast")}
              </Button>
            )}
            <p className="max-w-sm text-center text-xs text-fg-subtle">{t("rec.privacy")}</p>
          </div>
        </Card>
      </div>
    </div>
  );
}
