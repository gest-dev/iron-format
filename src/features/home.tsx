import { useState, type ReactNode } from "react";
import { Archive, AudioLines, Combine, FilePlus2, FileSearch, FileText, FolderPlus, Gauge, ImageDown, Minimize2, Monitor, Music, ScanText, Smartphone, Upload, Video } from "lucide-react";
import { dialogs } from "../lib/api";
import { formatBytes } from "../lib/format";
import { useI18n, type TKey } from "../i18n";
import { useApp, type Page } from "../stores/app";
import { useAddFiles } from "../components/files";
import { Badge, Button, Card, Notice } from "../components/ui";
import type { FileEntry } from "../types/api";

/** Módulo indicado para cada categoria de arquivo. */
export function moduleFor(category: string): Page {
  switch (category) {
    case "video":
      return "video";
    case "audio":
      return "audio";
    case "image":
      return "images";
    case "pdf":
    case "document":
      return "documents";
    case "archive":
      return "archives";
    default:
      return "inspector";
  }
}

/** Agrupa arquivos por módulo de destino. */
export function groupByModule(files: FileEntry[]): Map<Page, FileEntry[]> {
  const m = new Map<Page, FileEntry[]>();
  for (const f of files) {
    const k = moduleFor(f.category);
    m.set(k, [...(m.get(k) ?? []), f]);
  }
  return m;
}

/** Envia arquivos ao módulo certo (ou devolve grupos quando há tipos misturados). */
export function useRouteFiles() {
  const { setSelection, selection, go, page } = useApp();
  const add = useAddFiles();
  return async (paths: string[], forcePage?: Page): Promise<Map<Page, FileEntry[]> | null> => {
    const files = await add(paths);
    if (!files.length) return null;
    const target = forcePage ?? page;
    if (["video", "audio", "images", "documents", "archives"].includes(target)) {
      const cur = selection[target] ?? [];
      const seen = new Set(cur.map((f) => f.path));
      setSelection(target, [...cur, ...files.filter((f) => !seen.has(f.path))]);
      return null;
    }
    const groups = groupByModule(files);
    if (groups.size === 1) {
      const [mod, list] = [...groups.entries()][0]!;
      if (mod === "inspector") return groups;
      setSelection(mod, list);
      go(mod);
      return null;
    }
    return groups;
  };
}

const GOALS: Array<{ icon: ReactNode; label: TKey; page: Page; action?: string }> = [
  { icon: <Smartphone className="size-5" />, label: "home.goal.whatsapp", page: "video" },
  { icon: <Minimize2 className="size-5" />, label: "home.goal.reduce", page: "video" },
  { icon: <Music className="size-5" />, label: "home.goal.mp3", page: "video", action: "video_extract_audio" },
  { icon: <ImageDown className="size-5" />, label: "home.goal.photos", page: "images" },
  { icon: <Combine className="size-5" />, label: "home.goal.mergePdf", page: "documents", action: "pdf_merge" },
  { icon: <FileText className="size-5" />, label: "home.goal.toPdf", page: "documents", action: "office_convert" },
  { icon: <ScanText className="size-5" />, label: "home.goal.ocr", page: "documents", action: "ocr" },
  { icon: <Archive className="size-5" />, label: "home.goal.zip", page: "archives" },
  { icon: <Monitor className="size-5" />, label: "home.goal.record", page: "recorder" },
  { icon: <FileSearch className="size-5" />, label: "home.goal.inspect", page: "inspector" },
];

const MODULE_ICON: Partial<Record<Page, ReactNode>> = {
  video: <Video className="size-4" />,
  audio: <AudioLines className="size-4" />,
  images: <ImageDown className="size-4" />,
  documents: <FileText className="size-4" />,
  archives: <Archive className="size-4" />,
  inspector: <FileSearch className="size-4" />,
};

export function HomePage({ dragging }: { dragging: boolean }) {
  const { t, locale } = useI18n();
  const { caps, go, setSelection, jobs, setActionHint, settings } = useApp();
  const route = useRouteFiles();
  const [groups, setGroups] = useState<Map<Page, FileEntry[]> | null>(null);
  const running = jobs.filter((j) => j.status === "running").length;
  const missingEssential = caps?.ready && !caps.essential_ok;

  const pick = async (dir: boolean) => {
    const p = dir ? await dialogs.openDir(t("files.pickFolder")).then((d) => (d ? [d] : null)) : await dialogs.openFiles({ multiple: true });
    if (p) setGroups(await route(p, "home"));
  };

  return (
    <div className="flex flex-col gap-5">
      <header>
        <h1 className="text-2xl font-semibold text-fg">{t("home.title")}</h1>
        <p className="text-fg-muted">{t("home.subtitle")}</p>
      </header>

      {missingEssential && (
        <Notice tone="danger" title={t("home.missingTitle")}>
          {t("home.missing")}{" "}
          <button type="button" className="underline" onClick={() => go("settings")}>
            {t("nav.settings")}
          </button>
        </Notice>
      )}

      <div
        className={`flex flex-col items-center justify-center gap-4 rounded-2xl border-2 border-dashed px-6 py-12 text-center transition-colors ${dragging ? "border-accent bg-accent/10" : "border-line bg-surface"}`}
        aria-label={t("home.drop")}
      >
        <Upload className={`size-10 ${dragging ? "text-accent" : "text-fg-subtle"}`} aria-hidden />
        <div>
          <p className="text-lg font-medium text-fg">{t("home.drop")}</p>
          <p className="text-sm text-fg-subtle">{t("home.dropHint")}</p>
        </div>
        <div className="flex flex-wrap justify-center gap-2">
          <Button variant="primary" icon={<FilePlus2 className="size-4" />} onClick={() => pick(false)} data-open-files>
            {t("home.chooseFiles")}
          </Button>
          <Button icon={<FolderPlus className="size-4" />} onClick={() => pick(true)}>
            {t("home.chooseFolder")}
          </Button>
        </div>
      </div>

      {groups && (
        <Card title={t("home.mixed")}>
          <ul className="flex flex-col gap-2">
            {[...groups.entries()].map(([mod, list]) => (
              <li key={mod} className="flex items-center gap-3 rounded-lg bg-surface-2 px-3 py-2">
                <span className="text-accent">{MODULE_ICON[mod]}</span>
                <span className="flex-1 text-sm">
                  {t("home.groupN", { n: list.length })} · {formatBytes(list.reduce((a, f) => a + f.size, 0), locale)}
                </span>
                <Button
                  onClick={() => {
                    if (mod !== "inspector") setSelection(mod, list);
                    go(mod);
                  }}
                >
                  {t(`nav.${mod}` as TKey)}
                </Button>
              </li>
            ))}
          </ul>
        </Card>
      )}

      <section aria-labelledby="goals">
        <h2 id="goals" className="mb-3 text-sm font-semibold text-fg-muted">
          {t("home.whatToDo")}
        </h2>
        <div className="grid grid-cols-2 gap-3 md:grid-cols-3 xl:grid-cols-5">
          {GOALS.map((g) => (
            <button
              key={g.label}
              type="button"
              onClick={() => {
                if (g.action) setActionHint(g.page, g.action);
                go(g.page);
              }}
              className="flex flex-col items-start gap-2 rounded-xl border border-line bg-surface p-4 text-left transition-colors hover:border-accent"
            >
              <span className="text-accent">{g.icon}</span>
              <span className="text-sm font-medium text-fg">{t(g.label)}</span>
            </button>
          ))}
        </div>
      </section>

      <div className="flex flex-wrap items-center gap-2 text-xs text-fg-subtle">
        <Gauge className="size-4" aria-hidden />
        {caps?.ready ? (
          <>
            {caps.hw.some((h) => h.verified.length) ? <Badge tone="success">{t("home.gpuOn", { gpu: caps.hw.filter((h) => h.verified.length).map((h) => h.label).join(", ") })}</Badge> : <Badge>{t("home.cpuOnly")}</Badge>}
            <span>{t("home.engines", { n: caps.tools.filter((x) => x.available).length, total: caps.tools.length })}</span>
          </>
        ) : (
          <span>{t("set.detecting")}</span>
        )}
        {running > 0 && (
          <button type="button" className="ml-auto text-accent underline" onClick={() => go("queue")}>
            {t("home.running", { n: running })}
          </button>
        )}
        <span className="ml-auto">{t("home.local", { dir: settings.output_dir.replace(/^\/home\/[^/]+/, "~") })}</span>
      </div>
    </div>
  );
}
