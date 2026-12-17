import { useState } from "react";
import { Download as DownloadIcon, ListPlus, Search, ShieldAlert } from "lucide-react";
import { api } from "../lib/api";
import { formatBytes, formatDuration } from "../lib/format";
import { useI18n } from "../i18n";
import { useApp } from "../stores/app";
import { Button, Card, Notice, NumberInput, Select, TextInput, Toggle } from "../components/ui";
import type { RemoteInfo } from "../types/api";
import { Grid } from "./shared";

/** Converte a escolha simples em seletor do yt-dlp (altura máxima). */
export function formatSelector(choice: string): string {
  if (/^\d+$/.test(choice)) return `bv*[height<=${choice}]+ba/b[height<=${choice}]`;
  return choice;
}

/** Dias desde a versão do yt-dlp (AAAA.MM.DD); null se não der para saber. */
export function ytdlpAgeDays(version: string | null | undefined, now = new Date()): number | null {
  const m = /(\d{4})\.(\d{2})\.(\d{2})/.exec(version ?? "");
  if (!m) return null;
  const d = Date.UTC(Number(m[1]), Number(m[2]) - 1, Number(m[3]));
  return Math.floor((now.getTime() - d) / 86_400_000);
}

/** Validação local de URL (o backend valida de novo). */
export function checkUrl(u: string): boolean {
  try {
    const x = new URL(u.trim());
    return (x.protocol === "http:" || x.protocol === "https:") && !x.username && !x.password && !/\s/.test(u.trim());
  } catch {
    return false;
  }
}

export function DownloadsPage() {
  const { t, locale } = useI18n();
  const { settings, saveSettings, fail, toast, go, caps } = useApp();
  const ytdlp = caps?.tools.find((x) => x.id === "ytdlp");
  const age = ytdlpAgeDays(ytdlp?.version);
  const [url, setUrl] = useState("");
  const [info, setInfo] = useState<RemoteInfo | null>(null);
  const [busy, setBusy] = useState(false);
  const [format, setFormat] = useState("best");
  const [audio, setAudio] = useState("mp3");
  const [subs, setSubs] = useState(false);
  const [playlist, setPlaylist] = useState(false);
  const [limit, setLimit] = useState<number | null>(20);
  const [rate, setRate] = useState<number | null>(null);
  const [ack, setAck] = useState(false);
  const valid = checkUrl(url);

  const analyze = async () => {
    setBusy(true);
    setInfo(null);
    try {
      setInfo(await api.downloadInfo(url.trim()));
    } catch (e) {
      fail(e);
    } finally {
      setBusy(false);
    }
  };
  const enqueue = async () => {
    try {
      await api.createJobs({
        operation: { kind: "download", url: url.trim(), format: formatSelector(format), audio_format: format === "audio" ? audio : null, subtitles: subs, playlist, playlist_limit: playlist ? limit : null, rate_limit_kbps: rate },
        inputs: [],
      });
      toast({ kind: "success", title: t("op.queued", { n: 1 }), action: { label: t("nav.queue"), run: () => go("queue") } });
    } catch (e) {
      fail(e);
    }
  };

  return (
    <div className="flex flex-col gap-4">
      <header className="flex items-start gap-3">
        <div className="rounded-xl bg-accent/15 p-2.5 text-accent">
          <DownloadIcon className="size-5" />
        </div>
        <div>
          <h1 className="text-xl font-semibold">{t("nav.downloads")}</h1>
          <p className="text-sm text-fg-muted">{t("dl.subtitle")}</p>
        </div>
      </header>

      <Notice tone="warning" title={t("dl.legalTitle")}>
        {t("dl.legal")}
      </Notice>

      {age !== null && age > 60 && (
        <Notice tone="warning" title={t("dl.oldTitle", { version: ytdlp?.version ?? "" })}>
          {t("dl.old")}
          <code className="mt-1 block select-all rounded bg-surface-2 px-2 py-1 text-xs">pipx install "yt-dlp[default]"</code>
        </Notice>
      )}

      {!settings.downloads_enabled ? (
        <Card>
          <div className="flex flex-col items-start gap-3">
            <p className="flex items-center gap-2 text-sm text-fg">
              <ShieldAlert className="size-4 text-warning" aria-hidden /> {t("dl.disabled")}
            </p>
            <Toggle label={t("dl.ack")} checked={ack} onChange={setAck} />
            <Button variant="primary" disabled={!ack} onClick={() => saveSettings({ downloads_enabled: true })}>
              {t("dl.enable")}
            </Button>
          </div>
        </Card>
      ) : (
        <div className="grid gap-4 xl:grid-cols-2">
          <Card title={t("dl.source")}>
            <div className="flex flex-col gap-3">
              <TextInput type="url" label={t("dl.url")} value={url} onChange={setUrl} placeholder="https://" error={url && !valid ? t("dl.badUrl") : undefined} />
              <div className="flex gap-2">
                <Button icon={<Search className="size-4" />} busy={busy} disabled={!valid} onClick={analyze}>
                  {t("dl.analyze")}
                </Button>
              </div>
              {info && (
                <div className="rounded-lg bg-surface-2 p-3 text-sm">
                  <p className="font-medium text-fg">{info.title}</p>
                  <p className="text-xs text-fg-subtle">
                    {[info.uploader, info.duration ? formatDuration(info.duration) : null, info.is_playlist ? t("dl.playlistN", { n: info.entries }) : null].filter(Boolean).join(" · ")}
                  </p>
                  {info.formats.length > 0 && (
                    <p className="mt-1 text-xs text-fg-subtle">
                      {t("dl.formatsN", { n: info.formats.length })}
                      {info.formats.some((f) => f.filesize) && ` · ${t("dl.upTo", { size: formatBytes(Math.max(...info.formats.map((f) => f.filesize ?? 0)), locale) })}`}
                    </p>
                  )}
                </div>
              )}
            </div>
          </Card>
          <Card title={t("dl.options")}>
            <div className="flex flex-col gap-3">
              <Grid>
                <Select
                  label={t("dl.what")}
                  value={format}
                  onChange={setFormat}
                  options={[
                    { value: "best", label: t("dl.best") },
                    { value: "1080", label: t("dl.upto", { p: 1080 }) },
                    { value: "720", label: t("dl.upto", { p: 720 }) },
                    { value: "480", label: t("dl.upto", { p: 480 }) },
                    { value: "audio", label: t("dl.audioOnly") },
                  ]}
                />
                {format === "audio" && <Select label={t("audio.format")} value={audio} onChange={setAudio} options={["mp3", "m4a", "opus", "flac"].map((v) => ({ value: v, label: v.toUpperCase() }))} />}
                <NumberInput label={t("dl.rate")} value={rate} onChange={setRate} min={50} max={1000000} suffix="KB/s" placeholder={t("dl.noRate")} />
              </Grid>
              <Toggle label={t("dl.subs")} checked={subs} onChange={setSubs} />
              <Toggle label={t("dl.playlist")} checked={playlist} onChange={setPlaylist} />
              {playlist && <NumberInput label={t("dl.limit")} value={limit} onChange={setLimit} min={1} max={500} />}
              <p className="text-xs text-fg-subtle">{t("dl.privacy")}</p>
              <div className="flex justify-end">
                <Button variant="primary" icon={<ListPlus className="size-4" />} disabled={!valid} onClick={enqueue}>
                  {t("op.enqueue")}
                </Button>
              </div>
              <Button variant="ghost" onClick={() => saveSettings({ downloads_enabled: false })}>
                {t("dl.disable")}
              </Button>
            </div>
          </Card>
        </div>
      )}
    </div>
  );
}
