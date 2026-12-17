import { useCallback, useEffect, useState } from "react";
import { Disc3, DiscAlbum, FolderOpen, ListPlus, RefreshCw } from "lucide-react";
import { api, dialogs, isTauri } from "../lib/api";
import { formatBytes, formatDuration } from "../lib/format";
import { useI18n } from "../i18n";
import { useApp } from "../stores/app";
import { Button, Card, Empty, Notice, Select, Slider, TextInput, Toggle } from "../components/ui";
import type { CdTrack, DiscStatus } from "../types/api";
import { containerOptions, Grid } from "./shared";

function CdRipper() {
  const { t } = useI18n();
  const { fail, toast, go } = useApp();
  const [status, setStatus] = useState<DiscStatus | null>(null);
  const [device, setDevice] = useState("");
  const [tracks, setTracks] = useState<CdTrack[] | null>(null);
  const [picked, setPicked] = useState<number[]>([]);
  const [format, setFormat] = useState("flac");
  const [album, setAlbum] = useState("");
  const [artist, setArtist] = useState("");
  const [busy, setBusy] = useState(false);

  const refresh = useCallback(async () => {
    if (!isTauri()) return;
    try {
      const s = await api.listDrives();
      setStatus(s);
      setDevice((d) => d || s.drives.find((x) => x.readable)?.device || "");
    } catch (e) {
      fail(e);
    }
  }, [fail]);
  useEffect(() => {
    void refresh();
  }, [refresh]);

  const readToc = async () => {
    setBusy(true);
    try {
      const tr = await api.cdToc(device);
      setTracks(tr);
      setPicked(tr.map((x) => x.number));
    } catch (e) {
      setTracks(null);
      fail(e);
    } finally {
      setBusy(false);
    }
  };
  const enqueue = async () => {
    try {
      await api.createJobs({ operation: { kind: "cd_rip", device, tracks: picked, format, album: album.trim() || null, artist: artist.trim() || null }, inputs: [] });
      toast({ kind: "success", title: t("op.queued", { n: 1 }), action: { label: t("nav.queue"), run: () => go("queue") } });
    } catch (e) {
      fail(e);
    }
  };

  return (
    <Card title={t("disc.cd")} actions={<Button variant="ghost" icon={<RefreshCw className="size-4" />} onClick={refresh}>{t("common.refresh")}</Button>}>
      {!status?.drives.length ? (
        <Empty icon={<Disc3 className="size-8" />} title={t("disc.noDrive")}>
          <p className="text-sm">{t("disc.noDriveHint")}</p>
        </Empty>
      ) : (
        <div className="flex flex-col gap-3">
          {!status.cdparanoia && <Notice tone="warning">{t("disc.noParanoia")}</Notice>}
          <Grid>
            <Select
              label={t("disc.drive")}
              value={device}
              onChange={setDevice}
              options={status.drives.map((d) => ({ value: d.device, label: d.readable ? d.device : `${d.device} — ${d.reason ?? t("disc.unreadable")}`, disabled: !d.readable }))}
            />
            <div className="flex items-end">
              <Button busy={busy} disabled={!device} onClick={readToc}>
                {t("disc.readToc")}
              </Button>
            </div>
          </Grid>
          {tracks && (
            <>
              <ul className="grid max-h-60 gap-1 overflow-y-auto sm:grid-cols-2" aria-label={t("disc.tracks")}>
                {tracks.map((tr) => (
                  <li key={tr.number}>
                    <Toggle label={`${t("disc.track")} ${tr.number} · ${formatDuration(tr.seconds)}`} checked={picked.includes(tr.number)} onChange={(v) => setPicked(v ? [...picked, tr.number].sort((a, b) => a - b) : picked.filter((x) => x !== tr.number))} />
                  </li>
                ))}
              </ul>
              <Grid cols={3}>
                <Select label={t("audio.format")} value={format} onChange={setFormat} options={["flac", "mp3", "ogg", "opus", "wav", "m4a"].map((v) => ({ value: v, label: v.toUpperCase() }))} />
                <TextInput label={t("tags.album")} value={album} onChange={setAlbum} />
                <TextInput label={t("tags.artist")} value={artist} onChange={setArtist} />
              </Grid>
              <div className="flex justify-end">
                <Button variant="primary" icon={<ListPlus className="size-4" />} disabled={!picked.length} onClick={enqueue}>
                  {t("disc.rip", { n: picked.length })}
                </Button>
              </div>
            </>
          )}
        </div>
      )}
    </Card>
  );
}

function DvdConverter() {
  const { t } = useI18n();
  const { fail, toast, go, caps } = useApp();
  const [folder, setFolder] = useState<string | null>(null);
  const [titles, setTitles] = useState<[number, number][]>([]);
  const [title, setTitle] = useState(1);
  const [container, setContainer] = useState("mp4");
  const [quality, setQuality] = useState(70);

  const pick = async () => {
    const d = await dialogs.openDir(t("disc.pickDvd"));
    if (!d) return;
    try {
      const ts = await api.dvdTitles(d);
      setFolder(d);
      setTitles(ts);
      const biggest = [...ts].sort((a, b) => b[1] - a[1])[0];
      if (biggest) setTitle(biggest[0]);
      if (!ts.length) toast({ kind: "error", title: t("disc.noTitles") });
    } catch (e) {
      fail(e);
    }
  };
  const enqueue = async () => {
    if (!folder) return;
    try {
      await api.createJobs({ operation: { kind: "dvd_convert", title_set: title, convert: { container, quality } }, inputs: [folder] });
      toast({ kind: "success", title: t("op.queued", { n: 1 }), action: { label: t("nav.queue"), run: () => go("queue") } });
    } catch (e) {
      fail(e);
    }
  };
  return (
    <Card title={t("disc.dvd")}>
      <div className="flex flex-col gap-3">
        <Notice>{t("disc.dvdLegal")}</Notice>
        <div className="flex items-center gap-2">
          <Button icon={<FolderOpen className="size-4" />} onClick={pick}>
            {t("disc.pickDvd")}
          </Button>
          <span className="truncate text-sm text-fg-subtle">{folder ?? t("files.none")}</span>
        </div>
        {titles.length > 0 && (
          <>
            <Grid>
              <Select label={t("disc.title")} value={String(title)} onChange={(v) => setTitle(Number(v))} options={titles.map(([n, b]) => ({ value: String(n), label: `${t("disc.title")} ${n} · ${formatBytes(b)}` }))} hint={t("disc.titleHint")} />
              <Select label={t("video.container")} value={container} onChange={setContainer} options={containerOptions(caps)} />
            </Grid>
            <Slider label={t("video.quality")} value={quality} min={30} max={100} onChange={setQuality} />
            <div className="flex justify-end">
              <Button variant="primary" icon={<ListPlus className="size-4" />} onClick={enqueue}>
                {t("op.enqueue")}
              </Button>
            </div>
          </>
        )}
      </div>
    </Card>
  );
}

export function DiscsPage() {
  const { t } = useI18n();
  return (
    <div className="flex flex-col gap-4">
      <header className="flex items-start gap-3">
        <div className="rounded-xl bg-accent/15 p-2.5 text-accent">
          <DiscAlbum className="size-5" />
        </div>
        <div>
          <h1 className="text-xl font-semibold">{t("nav.discs")}</h1>
          <p className="text-sm text-fg-muted">{t("disc.subtitle")}</p>
        </div>
      </header>
      <div className="grid gap-4 xl:grid-cols-2">
        <CdRipper />
        <DvdConverter />
      </div>
    </div>
  );
}
