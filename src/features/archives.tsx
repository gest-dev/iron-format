import { useEffect, useState } from "react";
import { Archive, FileArchive, FolderInput, ShieldCheck, TriangleAlert } from "lucide-react";
import { api, isTauri } from "../lib/api";
import { formatBytes } from "../lib/format";
import { useI18n } from "../i18n";
import { defineAction, err, OperationPage, type AnyAction, type FormCtx } from "../components/operation";
import { Button, Notice, NumberInput, Select, Slider, TextInput, Toggle } from "../components/ui";
import type { ArchiveListing, FileEntry } from "../types/api";
import { ARCHIVE_EXTS, Grid, isArchive } from "./shared";

const FORMATS = [
  { value: "zip", label: "ZIP", enc: true },
  { value: "7z", label: "7z", enc: true },
  { value: "tar.gz", label: "tar.gz", enc: false },
  { value: "tar.xz", label: "tar.xz", enc: false },
  { value: "tar.zst", label: "tar.zst", enc: false },
  { value: "tar.bz2", label: "tar.bz2", enc: false },
  { value: "tar", label: "tar", enc: false },
];

const create = defineAction<{ format: string; level: number; encrypt: boolean; split: boolean; split_mb: number | null; name: string }>({
  id: "archive_create",
  label: "arc.create",
  description: "arc.create.desc",
  icon: <Archive className="size-4" />,
  defaults: { format: "zip", level: 5, encrypt: false, split: false, split_mb: 100, name: "" },
  accept: () => true,
  secret: (o) => (o.encrypt ? "set" : null),
  form: (o, set, ctx) => {
    const fmt = FORMATS.find((f) => f.value === o.format)!;
    return (
      <div className="flex flex-col gap-3">
        <Grid>
          <Select label={ctx.t("audio.format")} value={o.format} onChange={(format) => set({ format, encrypt: FORMATS.find((f) => f.value === format)?.enc ? o.encrypt : false })} options={FORMATS.map((f) => ({ value: f.value, label: f.label }))} />
          <TextInput label={ctx.t("arc.name")} value={o.name} onChange={(name) => set({ name })} placeholder={ctx.t("arc.namePh")} />
        </Grid>
        <Slider label={ctx.t("arc.level")} value={o.level} min={0} max={9} onChange={(level) => set({ level })} format={(v) => (v === 0 ? ctx.t("arc.store") : v >= 8 ? ctx.t("arc.max") : String(v))} />
        <Toggle label={ctx.t("arc.encrypt")} checked={o.encrypt} disabled={!fmt.enc} onChange={(encrypt) => set({ encrypt })} hint={fmt.enc ? (o.format === "7z" ? ctx.t("arc.enc7z") : ctx.t("arc.encZip")) : ctx.t("arc.encNo")} />
        {(o.format === "zip" || o.format === "7z") && (
          <Grid>
            <Toggle label={ctx.t("arc.split")} checked={o.split} onChange={(split) => set({ split })} />
            {o.split && <NumberInput label={ctx.t("arc.splitSize")} value={o.split_mb} onChange={(split_mb) => set({ split_mb })} min={1} max={100000} suffix="MB" />}
          </Grid>
        )}
        <p className="text-xs text-fg-subtle">{ctx.t("arc.createHint", { n: ctx.files.length })}</p>
      </div>
    );
  },
  build: (o, ctx) => {
    if (o.split && (!o.split_mb || o.split_mb < 1)) return err(ctx.t("split.err"));
    if (/[/\\]/.test(o.name)) return err(ctx.t("arc.err.name"));
    return { kind: "archive_create", format: o.format, level: o.level, encrypt: o.encrypt, split_mb: o.split ? o.split_mb : null, name: o.name.trim() };
  },
});

/** Lista o conteúdo do primeiro arquivo e permite escolher itens para extrair. */
function Contents({ file, selected, onSelect, ctx }: { file: FileEntry | undefined; selected: string[]; onSelect: (s: string[]) => void; ctx: FormCtx }) {
  const [listing, setListing] = useState<ArchiveListing | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [pw, setPw] = useState("");
  const [busy, setBusy] = useState(false);
  const load = async (password?: string) => {
    if (!file || !isTauri()) return;
    setBusy(true);
    try {
      setListing(await api.archiveList(file.path, password));
      setError(null);
    } catch (e) {
      setListing(null);
      setError((e as { message?: string }).message ?? String(e));
    } finally {
      setBusy(false);
    }
  };
  useEffect(() => {
    setListing(null);
    setError(null);
    void load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [file?.path]);
  if (!file) return null;
  return (
    <div className="flex flex-col gap-2 rounded-lg border border-line p-3">
      <p className="text-sm font-medium text-fg">{ctx.t("arc.contents", { name: file.name })}</p>
      {error && (
        <>
          <Notice tone="warning">{error}</Notice>
          <div className="flex items-end gap-2">
            <div className="flex-1">
              <TextInput type="password" label={ctx.t("secret.password")} value={pw} onChange={setPw} />
            </div>
            <Button busy={busy} disabled={!pw} onClick={() => load(pw)}>
              {ctx.t("arc.unlockList")}
            </Button>
          </div>
        </>
      )}
      {listing && (
        <>
          <p className="text-xs text-fg-subtle">
            {listing.format} · {ctx.t("arc.items", { n: listing.entries.length })} · {formatBytes(listing.total_size)} {listing.encrypted && `· ${ctx.t("arc.encrypted")}`}
          </p>
          {listing.warnings.map((w) => (
            <p key={w} className="flex items-center gap-1 text-xs text-warning">
              <TriangleAlert className="size-3.5" aria-hidden /> {w}
            </p>
          ))}
          <ul className="max-h-56 overflow-y-auto text-sm" aria-label={ctx.t("arc.contents", { name: file.name })}>
            {listing.entries.slice(0, 2000).map((e) => (
              <li key={e.path}>
                <label className="flex items-center gap-2 rounded px-1 py-0.5 hover:bg-surface-2">
                  <input type="checkbox" checked={selected.includes(e.path)} onChange={(ev) => onSelect(ev.target.checked ? [...selected, e.path] : selected.filter((x) => x !== e.path))} />
                  <span className="min-w-0 flex-1 truncate font-mono text-xs" title={e.path}>
                    {e.path}
                    {e.is_dir && "/"}
                    {e.is_link && ` → ${e.link_target ?? "?"}`}
                  </span>
                  {!e.is_dir && <span className="shrink-0 text-xs text-fg-subtle">{formatBytes(e.size)}</span>}
                </label>
              </li>
            ))}
          </ul>
          <p className="text-xs text-fg-subtle">{selected.length ? ctx.t("arc.selectedN", { n: selected.length }) : ctx.t("arc.allItems")}</p>
        </>
      )}
    </div>
  );
}

const extract = defineAction<{ items: string[]; encrypted: boolean }>({
  id: "archive_extract",
  label: "arc.extract",
  description: "arc.extract.desc",
  icon: <FolderInput className="size-4" />,
  defaults: { items: [], encrypted: false },
  accept: isArchive,
  secret: (o) => (o.encrypted ? "enter" : null),
  form: (o, set, ctx) => (
    <div className="flex flex-col gap-3">
      <Toggle label={ctx.t("arc.isEncrypted")} checked={o.encrypted} onChange={(encrypted) => set({ encrypted })} />
      <Notice>{ctx.t("arc.safety")}</Notice>
    </div>
  ),
  extra: (o, set, ctx) => (ctx.files.length === 1 ? <Contents file={ctx.files[0]} selected={o.items} onSelect={(items) => set({ items })} ctx={ctx} /> : null),
  build: (o, ctx) => (o.items.length && ctx.files.length > 1 ? err(ctx.t("arc.err.items")) : { kind: "archive_extract", items: o.items, encrypted: o.encrypted }),
});

const test = defineAction<Record<string, never>>({
  id: "archive_test",
  label: "arc.test",
  description: "arc.test.desc",
  icon: <ShieldCheck className="size-4" />,
  defaults: {},
  accept: isArchive,
  build: () => ({ kind: "archive_test" }),
});

export const ARCHIVE_ACTIONS: AnyAction[] = [create, extract, test];

export function ArchivesPage() {
  const { t } = useI18n();
  return <OperationPage module="archives" title={t("nav.archives")} subtitle={t("arc.subtitle")} icon={<FileArchive className="size-5" />} actions={ARCHIVE_ACTIONS} extensions={ARCHIVE_EXTS} />;
}

