// Seleção de arquivos: soltar, escolher por diálogo, miniaturas e ordenação.
import { useEffect, useState } from "react";
import { ArrowDown, ArrowUp, FilePlus2, FileQuestion, FolderPlus, Trash2, X } from "lucide-react";
import { api, dialogs, isTauri } from "../lib/api";
import { formatBytes, formatDuration } from "../lib/format";
import { useI18n } from "../i18n";
import { useApp } from "../stores/app";
import type { FileEntry } from "../types/api";
import { Button, IconButton } from "./ui";

const thumbCache = new Map<string, string | null>();

export function Thumb({ file, size = 48 }: { file: FileEntry; size?: number }) {
  const [src, setSrc] = useState<string | null | undefined>(thumbCache.get(file.path));
  useEffect(() => {
    if (src !== undefined || !isTauri() || !["video", "image", "pdf"].includes(file.category)) return;
    let alive = true;
    api
      .thumbnail(file.path, 160)
      .then((s) => {
        thumbCache.set(file.path, s);
        if (alive) setSrc(s);
      })
      .catch(() => {
        thumbCache.set(file.path, null);
        if (alive) setSrc(null);
      });
    return () => {
      alive = false;
    };
  }, [file.path, file.category, src]);
  return (
    <div className="flex shrink-0 items-center justify-center overflow-hidden rounded-md bg-surface-3" style={{ width: size, height: size }}>
      {src ? <img src={src} alt="" className="size-full object-cover" draggable={false} /> : <FileQuestion className="size-5 text-fg-subtle" aria-hidden />}
    </div>
  );
}

export function fileSummary(f: FileEntry, locale: string): string {
  const parts = [f.ext.toUpperCase(), formatBytes(f.size, locale)];
  if (f.width && f.height) parts.push(`${f.width}×${f.height}`);
  if (f.duration) parts.push(formatDuration(f.duration));
  if (f.pages) parts.push(`${f.pages} p.`);
  if (f.video_codec) parts.push(f.video_codec);
  if (f.audio_codec) parts.push(f.audio_codec);
  return parts.join(" · ");
}

/** Inspeciona caminhos e informa arquivos ignorados. */
export function useAddFiles() {
  const { toast, fail } = useApp();
  const { t } = useI18n();
  return async (paths: string[], opts: { recursive?: boolean; accept?: (f: FileEntry) => boolean } = {}): Promise<FileEntry[]> => {
    if (!paths.length) return [];
    try {
      const r = await api.inspectFiles(paths, { recursive: opts.recursive ?? true, probe: true });
      const ok = opts.accept ? r.files.filter(opts.accept) : r.files;
      const rejected = r.files.length - ok.length + r.skipped.length;
      if (rejected > 0) {
        const first = r.skipped[0];
        toast({ kind: "info", title: t("files.skipped", { n: rejected }), detail: first ? `${first[0].split("/").pop()}: ${first[1]}` : t("files.wrongType") });
      }
      if (r.hidden_skipped > 0) toast({ kind: "info", title: t("files.hiddenSkipped", { n: r.hidden_skipped }) });
      return ok;
    } catch (e) {
      fail(e);
      return [];
    }
  };
}

export function FilePicker({ files, onChange, accept, extensions, multiple = true, orderable, emptyHint }: {
  files: FileEntry[];
  onChange: (f: FileEntry[]) => void;
  accept?: (f: FileEntry) => boolean;
  extensions?: string[];
  multiple?: boolean;
  orderable?: boolean;
  emptyHint?: string;
}) {
  const { t, locale } = useI18n();
  const add = useAddFiles();
  const merge = (more: FileEntry[]) => {
    const seen = new Set(files.map((f) => f.path));
    const next = multiple ? [...files, ...more.filter((f) => !seen.has(f.path))] : more.slice(0, 1);
    onChange(next);
  };
  const pickFiles = async () => {
    const p = await dialogs.openFiles({ multiple, extensions });
    if (p) merge(await add(p, { accept }));
  };
  const pickDir = async () => {
    const d = await dialogs.openDir(t("files.pickFolder"));
    if (d) merge(await add([d], { accept, recursive: true }));
  };
  const move = (i: number, d: -1 | 1) => {
    const n = [...files];
    const j = i + d;
    if (j < 0 || j >= n.length) return;
    [n[i], n[j]] = [n[j]!, n[i]!];
    onChange(n);
  };
  const total = files.reduce((a, f) => a + f.size, 0);
  return (
    <div className="flex flex-col gap-3">
      <div className="flex flex-wrap items-center gap-2">
        <Button icon={<FilePlus2 className="size-4" />} onClick={pickFiles} data-open-files>
          {multiple ? t("files.add") : t("files.choose")}
        </Button>
        {multiple && (
          <Button icon={<FolderPlus className="size-4" />} onClick={pickDir}>
            {t("files.addFolder")}
          </Button>
        )}
        {files.length > 0 && (
          <>
            <span className="text-xs text-fg-subtle" aria-live="polite">
              {t("files.count", { n: files.length, size: formatBytes(total, locale) })}
            </span>
            <Button variant="ghost" className="ml-auto" icon={<Trash2 className="size-4" />} onClick={() => onChange([])}>
              {t("files.clear")}
            </Button>
          </>
        )}
      </div>
      {files.length === 0 ? (
        <div className="rounded-lg border-2 border-dashed border-line px-4 py-8 text-center text-sm text-fg-subtle">{emptyHint ?? t("files.dropHere")}</div>
      ) : (
        <ul className="flex max-h-72 flex-col gap-1 overflow-y-auto pr-1" aria-label={t("files.selected")}>
          {files.map((f, i) => (
            <li key={f.path} className="flex items-center gap-3 rounded-lg bg-surface-2 px-2 py-1.5">
              <Thumb file={f} size={40} />
              <div className="min-w-0 flex-1">
                <p className="truncate text-sm text-fg" title={f.path}>
                  {orderable && <span className="mr-1 text-fg-subtle">{i + 1}.</span>}
                  {f.name}
                </p>
                <p className="truncate text-xs text-fg-subtle">{fileSummary(f, locale)}</p>
              </div>
              {orderable && (
                <>
                  <IconButton label={t("common.moveUp")} icon={<ArrowUp className="size-4" />} disabled={i === 0} onClick={() => move(i, -1)} />
                  <IconButton label={t("common.moveDown")} icon={<ArrowDown className="size-4" />} disabled={i === files.length - 1} onClick={() => move(i, 1)} />
                </>
              )}
              <IconButton label={t("common.remove")} icon={<X className="size-4" />} onClick={() => onChange(files.filter((x) => x.path !== f.path))} />
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

/** Escolha de um único arquivo auxiliar (legenda, áudio, logotipo…), guardando o caminho. */
export function AuxFile({ label, value, onChange, extensions }: { label: string; value: string; onChange: (v: string) => void; extensions: string[] }) {
  const { t } = useI18n();
  return (
    <div className="flex flex-col gap-1">
      <span className="text-xs font-medium text-fg-muted">{label}</span>
      <div className="flex items-center gap-2">
        <Button
          onClick={async () => {
            const p = await dialogs.openFiles({ multiple: false, extensions });
            if (p?.[0]) onChange(p[0]);
          }}
        >
          {t("files.choose")}
        </Button>
        <span className="min-w-0 flex-1 truncate text-sm text-fg-subtle" title={value}>
          {value ? value.split("/").pop() : t("files.none")}
        </span>
        {value && <IconButton label={t("common.remove")} icon={<X className="size-4" />} onClick={() => onChange("")} />}
      </div>
    </div>
  );
}
