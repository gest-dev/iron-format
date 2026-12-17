import { useEffect, useState } from "react";
import { CheckCircle2, Copy, Download, FolderOpen, RefreshCw, Settings2, Star, Trash2, Upload, XCircle, Bookmark } from "lucide-react";
import { api, dialogs } from "../lib/api";
import { formatBytes } from "../lib/format";
import { useI18n } from "../i18n";
import { useApp } from "../stores/app";
import { opLabel } from "../components/jobs";
import { Badge, Button, Card, Empty, IconButton, NumberInput, Select, Slider, Toggle } from "../components/ui";
import type { CacheInfo } from "../types/api";
import { Grid } from "./shared";
import { LogoMark, Wordmark } from "../components/brand";

export function PresetsPage() {
  const { t } = useI18n();
  const { presets, refreshPresets, fail, toast } = useApp();
  const user = presets.filter((p) => !p.builtin);
  const builtin = presets.filter((p) => p.builtin);
  const del = async (id: string) => {
    try {
      await api.deletePreset(id);
      await refreshPresets();
    } catch (e) {
      fail(e);
    }
  };
  const exp = async () => {
    const dest = await dialogs.saveFile("ironformat-predefinicoes.json", ["json"]);
    if (!dest) return;
    try {
      const n = await api.exportPresets(dest);
      toast({ kind: "success", title: t("presets.exported", { n }) });
    } catch (e) {
      fail(e);
    }
  };
  const imp = async () => {
    const p = await dialogs.openFiles({ multiple: false, extensions: ["json"] });
    if (!p?.[0]) return;
    try {
      const n = await api.importPresets(p[0]);
      await refreshPresets();
      toast({ kind: "success", title: t("presets.imported", { n }) });
    } catch (e) {
      fail(e);
    }
  };
  return (
    <div className="flex flex-col gap-4">
      <header className="flex flex-wrap items-center gap-3">
        <div className="rounded-xl bg-accent/15 p-2.5 text-accent">
          <Bookmark className="size-5" />
        </div>
        <div className="flex-1">
          <h1 className="text-xl font-semibold">{t("nav.presets")}</h1>
          <p className="text-sm text-fg-muted">{t("presets.subtitle")}</p>
        </div>
        <Button icon={<Upload className="size-4" />} onClick={imp}>
          {t("presets.import")}
        </Button>
        <Button icon={<Download className="size-4" />} disabled={!user.length} onClick={exp}>
          {t("presets.export")}
        </Button>
      </header>
      <Card title={t("presets.mine")}>
        {user.length === 0 ? (
          <Empty icon={<Star className="size-8" />} title={t("presets.none")}>
            <p className="text-sm">{t("presets.noneHint")}</p>
          </Empty>
        ) : (
          <ul className="flex flex-col gap-1">
            {user.map((p) => (
              <li key={p.id} className="flex items-center gap-3 rounded-lg bg-surface-2 px-3 py-2">
                <Star className="size-4 text-warning" aria-hidden />
                <span className="flex-1 text-sm">{p.name}</span>
                <Badge>{opLabel(p.operation.kind, t)}</Badge>
                <IconButton label={t("common.remove")} icon={<Trash2 className="size-4" />} onClick={() => del(p.id)} />
              </li>
            ))}
          </ul>
        )}
      </Card>
      <Card title={t("presets.builtin")}>
        <ul className="grid gap-1 md:grid-cols-2">
          {builtin.map((p) => (
            <li key={p.id} className="flex items-center gap-2 rounded-lg px-2 py-1.5 text-sm">
              <span className="flex-1">{p.name}</span>
              <Badge>{opLabel(p.operation.kind, t)}</Badge>
            </li>
          ))}
        </ul>
      </Card>
    </div>
  );
}

function Engines() {
  const { t } = useI18n();
  const { caps, refreshCaps, fail, toast } = useApp();
  const [busy, setBusy] = useState(false);
  const missing = caps?.tools.filter((x) => !x.available) ?? [];
  const cmd = missing.length ? `sudo apt install ${[...new Set(missing.map((m) => m.package))].join(" ")}` : "";
  return (
    <Card
      title={t("set.engines")}
      actions={
        <Button
          variant="ghost"
          busy={busy}
          icon={<RefreshCw className="size-4" />}
          onClick={async () => {
            setBusy(true);
            try {
              await refreshCaps();
            } catch (e) {
              fail(e);
            } finally {
              setBusy(false);
            }
          }}
        >
          {t("set.redetect")}
        </Button>
      }
    >
      {!caps?.ready ? (
        <p className="text-sm text-fg-muted">{t("set.detecting")}</p>
      ) : (
        <div className="flex flex-col gap-3">
          <ul className="grid gap-1 md:grid-cols-2">
            {caps.tools.map((x) => (
              <li key={x.id} className="flex items-start gap-2 rounded-lg px-2 py-1.5">
                {x.available ? <CheckCircle2 className="mt-0.5 size-4 shrink-0 text-success" aria-label={t("set.available")} /> : <XCircle className="mt-0.5 size-4 shrink-0 text-danger" aria-label={t("set.missing")} />}
                <div className="min-w-0">
                  <p className="text-sm text-fg">
                    {x.name} {x.level === "essential" && <Badge tone="accent">{t("set.essential")}</Badge>}
                  </p>
                  <p className="truncate text-xs text-fg-subtle" title={x.version ?? ""}>
                    {x.available ? (x.version ?? x.path) : `${x.purpose} — ${t("set.package")}: ${x.package}`}
                  </p>
                </div>
              </li>
            ))}
          </ul>
          {cmd && (
            <div className="flex items-center gap-2 rounded-lg bg-ink px-3 py-2">
              <code className="selectable flex-1 font-mono text-xs text-fg-muted">{cmd}</code>
              <IconButton
                label={t("common.copy")}
                icon={<Copy className="size-4" />}
                onClick={() => {
                  void navigator.clipboard?.writeText(cmd);
                  toast({ kind: "info", title: t("common.copied") });
                }}
              />
            </div>
          )}
          <div>
            <p className="mb-1 text-xs font-medium text-fg-muted">{t("set.gpu")}</p>
            <ul className="flex flex-col gap-1 text-sm">
              {caps.hw.map((h) => (
                <li key={h.id} className="flex flex-wrap items-center gap-2">
                  {h.verified.length ? <Badge tone="success">{h.label}</Badge> : <Badge>{h.label}</Badge>}
                  <span className="text-xs text-fg-subtle">{h.verified.length ? `${t("set.verified")}: ${h.verified.join(", ")}` : (h.reason ?? t("set.notAvailable"))}</span>
                </li>
              ))}
            </ul>
          </div>
          <p className="text-xs text-fg-subtle">
            {caps.os.pretty_name} · {caps.os.arch} · {caps.session.session_type || "?"}
            {caps.session.desktop ? ` · ${caps.session.desktop}` : ""}
          </p>
          {caps.problems.map((p) => (
            <p key={p} className="text-xs text-warning">
              {p}
            </p>
          ))}
        </div>
      )}
    </Card>
  );
}

export function SettingsPage() {
  const { t } = useI18n();
  const { settings: s, saveSettings, info, fail, toast } = useApp();
  const [cache, setCache] = useState<CacheInfo | null>(null);
  useEffect(() => {
    api.cacheInfo().then(setCache).catch(() => {});
  }, []);
  const set = (p: Partial<typeof s>) => void saveSettings(p);
  const diag = async () => {
    try {
      const text = await api.exportDiagnostics();
      const dest = await dialogs.saveFile("ironformat-diagnostico.txt", ["txt"]);
      if (dest) {
        await api.saveReport(dest, text);
        toast({ kind: "success", title: t("set.diagSaved") });
      }
    } catch (e) {
      fail(e);
    }
  };
  return (
    <div className="flex flex-col gap-4">
      <header className="flex items-start gap-3">
        <div className="rounded-xl bg-accent/15 p-2.5 text-accent">
          <Settings2 className="size-5" />
        </div>
        <div>
          <h1 className="text-xl font-semibold">{t("nav.settings")}</h1>
          <p className="text-sm text-fg-muted">{t("set.subtitle")}</p>
        </div>
      </header>
      <div className="grid gap-4 xl:grid-cols-2">
        <Card title={t("set.general")}>
          <div className="flex flex-col gap-4">
            <Grid>
              <Select label={t("set.language")} value={s.language} onChange={(language) => set({ language })} options={[{ value: "pt-BR", label: "Português (Brasil)" }, { value: "en", label: "English" }, { value: "system", label: t("set.system") }]} />
              <Select label={t("set.theme")} value={s.theme} onChange={(theme) => set({ theme })} options={[{ value: "dark", label: t("set.dark") }, { value: "light", label: t("set.light") }, { value: "system", label: t("set.system") }]} />
            </Grid>
            <Slider label={t("set.fontScale")} value={s.font_scale} min={0.85} max={1.5} step={0.05} onChange={(font_scale) => set({ font_scale })} format={(v) => `${Math.round(v * 100)}%`} />
            <Toggle label={t("set.reduceMotion")} checked={s.reduce_motion} onChange={(reduce_motion) => set({ reduce_motion })} />
            <Toggle label={t("set.advanced")} checked={s.advanced_mode} onChange={(advanced_mode) => set({ advanced_mode })} hint={t("set.advancedHint")} />
          </div>
        </Card>
        <Card title={t("set.output")}>
          <div className="flex flex-col gap-4">
            <div className="flex flex-col gap-1">
              <span className="text-xs font-medium text-fg-muted">{t("output.folder")}</span>
              <div className="flex items-center gap-2">
                <Button
                  icon={<FolderOpen className="size-4" />}
                  onClick={async () => {
                    const d = await dialogs.openDir(t("output.folder"));
                    if (d) set({ output_dir: d });
                  }}
                >
                  {t("output.change")}
                </Button>
                <span className="truncate text-sm text-fg-subtle">{s.output_dir}</span>
              </div>
            </div>
            <Toggle label={t("output.sameAsSource")} checked={s.same_as_source} onChange={(same_as_source) => set({ same_as_source })} />
            <Toggle label={t("output.subfolder")} checked={s.subfolder_by_type} onChange={(subfolder_by_type) => set({ subfolder_by_type })} />
            <Select label={t("output.conflict")} value={s.conflict} onChange={(conflict) => set({ conflict })} options={[{ value: "rename", label: t("output.conflict.rename") }, { value: "skip", label: t("output.conflict.skip") }, { value: "overwrite", label: t("output.conflict.overwrite") }]} />
            <Toggle label={t("set.preserveMeta")} checked={s.preserve_metadata} onChange={(preserve_metadata) => set({ preserve_metadata })} />
          </div>
        </Card>
        <Card title={t("set.performance")}>
          <div className="flex flex-col gap-4">
            <NumberInput label={t("set.parallel")} value={s.max_parallel} onChange={(v) => v && set({ max_parallel: v })} min={1} max={8} hint={t("set.parallelHint")} />
            <Select label={t("video.hw")} value={s.hw} onChange={(hw) => set({ hw })} options={[{ value: "auto", label: t("video.hw.auto") }, { value: "cpu", label: t("video.hw.cpu") }, { value: "vaapi", label: "VA-API" }, { value: "nvenc", label: "NVENC" }, { value: "qsv", label: "Quick Sync" }]} />
            <Toggle label={t("video.hwFallback")} checked={s.hw_fallback_cpu} onChange={(hw_fallback_cpu) => set({ hw_fallback_cpu })} />
          </div>
        </Card>
        <Card title={t("set.notifications")}>
          <div className="flex flex-col gap-4">
            <Toggle label={t("set.notifyJob")} checked={s.notify_job} onChange={(notify_job) => set({ notify_job })} />
            <Toggle label={t("set.notifyQueue")} checked={s.notify_queue} onChange={(notify_queue) => set({ notify_queue })} />
            <Toggle label={t("set.askClose")} checked={s.ask_on_close_with_jobs} onChange={(ask_on_close_with_jobs) => set({ ask_on_close_with_jobs })} />
          </div>
        </Card>
        <Card title={t("set.privacy")}>
          <div className="flex flex-col gap-4">
            <Toggle label={t("set.keepHistory")} checked={s.keep_history} onChange={(keep_history) => set({ keep_history })} />
            <Toggle label={t("set.storePaths")} checked={s.history_store_paths} onChange={(history_store_paths) => set({ history_store_paths })} hint={t("set.storePathsHint")} />
            <Toggle label={t("set.downloads")} checked={s.downloads_enabled} onChange={(downloads_enabled) => set({ downloads_enabled })} hint={t("set.downloadsHint")} />
            <p className="text-xs text-fg-subtle">{t("set.noTelemetry")}</p>
          </div>
        </Card>
        <Card title={t("set.storage")}>
          <div className="flex flex-col gap-4">
            <NumberInput label={t("set.thumbCache")} value={s.thumbnail_cache_mb} onChange={(v) => v && set({ thumbnail_cache_mb: v })} min={16} max={4096} suffix="MB" />
            <div className="flex items-center gap-3">
              <span className="text-sm text-fg-muted">{t("set.cacheUse", { size: formatBytes(cache?.bytes ?? 0) })}</span>
              <Button
                variant="ghost"
                onClick={async () => {
                  try {
                    const freed = await api.clearCache();
                    toast({ kind: "success", title: t("set.cacheCleared", { size: formatBytes(freed) }) });
                    setCache(await api.cacheInfo());
                  } catch (e) {
                    fail(e);
                  }
                }}
              >
                {t("set.clearCache")}
              </Button>
            </div>
            {info && (
              <dl className="selectable text-xs text-fg-subtle">
                <div>
                  {t("set.data")}: {info.data_dir}
                </div>
                <div>
                  {t("set.config")}: {info.config_dir}
                </div>
                <div>Cache: {info.cache_dir}</div>
              </dl>
            )}
          </div>
        </Card>
      </div>
      <Engines />
      <Card title={t("set.about")}>
        <div className="flex flex-wrap items-center gap-3 text-sm text-fg-muted">
          <LogoMark className="size-12" />
          <span className="flex flex-col">
            <span className="text-base">
              <Wordmark /> <span className="text-fg-muted">{info?.version ?? ""}</span>
            </span>
            <span>GestDev · {t("app.slogan")}</span>
          </span>
          {info && <span className="text-xs text-fg-subtle">{info.arch} · schema {info.schema}</span>}
          <Button variant="ghost" className="ml-auto" onClick={diag}>
            {t("set.diag")}
          </Button>
          <Button variant="ghost" onClick={() => set({ first_run_done: false })}>
            {t("set.rerunWizard")}
          </Button>
        </div>
      </Card>
    </div>
  );
}
