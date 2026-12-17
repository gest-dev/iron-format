// Página genérica de operação: arquivos → ação → opções → destino → fila.
import { useEffect, useMemo, useState, type ReactNode } from "react";
import { FolderOpen, ListPlus, Play, Save, Sparkles, Star } from "lucide-react";
import { api, dialogs } from "../lib/api";
import { useI18n, type TKey } from "../i18n";
import { useApp } from "../stores/app";
import type { Capabilities, FileEntry, OperationSpec, OutputPolicy, Settings } from "../types/api";
import { FilePicker } from "./files";
import { Button, Card, Modal, Notice, Select, TextInput, Toggle } from "./ui";

export interface FormCtx {
  files: FileEntry[];
  caps: Capabilities | null;
  settings: Settings;
  t: (k: TKey, v?: Record<string, string | number>) => string;
}

export interface ActionDef<O> {
  /** Igual ao `kind` da operação sempre que possível (usado para aplicar presets). */
  id: string;
  kinds?: string[];
  label: TKey;
  description: TKey;
  icon: ReactNode;
  defaults: O;
  minFiles?: number;
  maxFiles?: number;
  noInputs?: boolean;
  orderable?: boolean;
  accept?: (f: FileEntry) => boolean;
  /** "set" pede senha + confirmação; "enter" pede a senha existente; função decide pelas opções. */
  secret?: "set" | "enter" | ((o: O) => "set" | "enter" | null);
  requires?: string[];
  form?: (o: O, set: (p: Partial<O>) => void, ctx: FormCtx) => ReactNode;
  /** Retorna a operação ou uma mensagem de erro de validação. */
  build: (o: O, ctx: FormCtx) => OperationSpec | { error: string };
  fromSpec?: (spec: OperationSpec, defaults: O) => O;
  extra?: (o: O, set: (p: Partial<O>) => void, ctx: FormCtx) => ReactNode;
}

// Ações com tipos de opções diferentes convivem na mesma lista.
// eslint-disable-next-line @typescript-eslint/no-explicit-any
export type AnyAction = ActionDef<any>;

export function defineAction<O>(a: ActionDef<O>): ActionDef<O> {
  return a;
}

export function OutputOptions({ value, onChange }: { value: OutputPolicy; onChange: (v: OutputPolicy) => void }) {
  const { t } = useI18n();
  const { settings } = useApp();
  const dir = value.dir ?? settings.output_dir;
  return (
    <div className="grid gap-3 md:grid-cols-2">
      <div className="flex flex-col gap-1 md:col-span-2">
        <span className="text-xs font-medium text-fg-muted">{t("output.folder")}</span>
        <div className="flex items-center gap-2">
          <Button
            icon={<FolderOpen className="size-4" />}
            disabled={!!value.same_as_source}
            onClick={async () => {
              const d = await dialogs.openDir(t("output.folder"));
              if (d) onChange({ ...value, dir: d });
            }}
          >
            {t("output.change")}
          </Button>
          <span className="min-w-0 flex-1 truncate text-sm text-fg-subtle" title={dir}>
            {value.same_as_source ? t("output.sameAsSource") : dir || "~/IronFormat"}
          </span>
        </div>
      </div>
      <Toggle label={t("output.sameAsSource")} checked={!!value.same_as_source} onChange={(v) => onChange({ ...value, same_as_source: v })} />
      <Toggle label={t("output.subfolder")} checked={!!value.subfolder_by_type} onChange={(v) => onChange({ ...value, subfolder_by_type: v })} />
      <Select
        label={t("output.conflict")}
        value={value.conflict ?? "rename"}
        onChange={(v) => onChange({ ...value, conflict: v })}
        options={[
          { value: "rename", label: t("output.conflict.rename") },
          { value: "skip", label: t("output.conflict.skip") },
          { value: "overwrite", label: t("output.conflict.overwrite") },
        ]}
        hint={value.conflict === "overwrite" ? t("output.conflict.overwriteHint") : undefined}
      />
    </div>
  );
}

function SecretFields({ mode, value, onChange }: { mode: "set" | "enter"; value: { pw: string; confirm: string }; onChange: (v: { pw: string; confirm: string }) => void }) {
  const { t } = useI18n();
  const mismatch = mode === "set" && value.confirm.length > 0 && value.pw !== value.confirm;
  return (
    <div className="grid gap-3 md:grid-cols-2">
      <TextInput type="password" label={t("secret.password")} value={value.pw} onChange={(pw) => onChange({ ...value, pw })} hint={t("secret.hint")} />
      {mode === "set" && (
        <TextInput type="password" label={t("secret.confirm")} value={value.confirm} onChange={(confirm) => onChange({ ...value, confirm })} error={mismatch ? t("secret.mismatch") : undefined} />
      )}
    </div>
  );
}

function specToOptions<O>(spec: OperationSpec, defaults: O): O {
  const { kind: _kind, ...rest } = spec as Record<string, unknown>;
  void _kind;
  return { ...(defaults as object), ...rest } as O;
}

export function OperationPage({ module, title, subtitle, icon, actions, accept, extensions, presetCategory, header }: {
  module: string;
  title: string;
  subtitle: string;
  icon: ReactNode;
  actions: AnyAction[];
  accept?: (f: FileEntry) => boolean;
  extensions?: string[];
  presetCategory?: string | string[];
  header?: ReactNode;
}) {
  const { t } = useI18n();
  const app = useApp();
  const { caps, settings, selection, setSelection, presets, toast, fail, go, refreshPresets, actionHint } = app;
  const files = selection[module] ?? [];
  // A dica vem como "acao|marca" para que repetir o mesmo atalho funcione.
  const hint = actionHint[module];
  const hinted = hint?.split("|")[0];
  const [actionId, setActionId] = useState(hinted && actions.some((a) => a.id === hinted) ? hinted : actions[0]!.id);
  useEffect(() => {
    const id = hint?.split("|")[0];
    if (id && actions.some((a) => a.id === id)) setActionId(id);
  }, [hint, actions]);
  const action = actions.find((a) => a.id === actionId) ?? actions[0]!;
  const [optsBy, setOptsBy] = useState<Record<string, unknown>>({});
  const opts = (optsBy[action.id] ?? action.defaults) as Record<string, unknown>;
  const setOpts = (p: Record<string, unknown>) => setOptsBy((s) => ({ ...s, [action.id]: { ...((s[action.id] as object) ?? action.defaults), ...p } }));
  const [output, setOutput] = useState<OutputPolicy>({});
  const [secret, setSecret] = useState({ pw: "", confirm: "" });
  const [busy, setBusy] = useState(false);
  const [presetName, setPresetName] = useState<string | null>(null);

  const ctx: FormCtx = { files, caps, settings, t };
  const accepted = action.accept ?? accept;
  const usable = accepted ? files.filter(accepted) : files;
  const secretMode = typeof action.secret === "function" ? action.secret(opts) : (action.secret ?? null);
  const missingTools = (action.requires ?? []).filter((id) => caps?.ready && !caps.tools.some((x) => x.id === id && x.available));
  const cats = useMemo(() => (Array.isArray(presetCategory) ? presetCategory : [presetCategory ?? module]), [presetCategory, module]);
  const goals = useMemo(() => presets.filter((p) => cats.includes(p.category) && actions.some((a) => a.id === p.operation.kind || a.kinds?.includes(p.operation.kind))), [presets, cats, actions]);

  const built = action.build(opts, { ...ctx, files: usable });
  const min = action.noInputs ? 0 : (action.minFiles ?? 1);
  let problem: string | null = null;
  if (usable.length < min) problem = min > 1 ? t("op.needFiles", { n: min }) : t("op.needFile");
  else if (action.maxFiles && usable.length > action.maxFiles) problem = t("op.tooManyFiles", { n: action.maxFiles });
  else if ("error" in built) problem = String(built.error);
  else if (secretMode && !secret.pw) problem = t("secret.required");
  else if (secretMode === "set" && secret.pw !== secret.confirm) problem = t("secret.mismatch");
  else if (missingTools.length) problem = t("op.missingTool", { tools: missingTools.join(", ") });

  const applyPreset = (spec: OperationSpec) => {
    const target = actions.find((a) => a.id === spec.kind || a.kinds?.includes(spec.kind));
    if (!target) return;
    setActionId(target.id);
    const o = target.fromSpec ? target.fromSpec(spec, target.defaults) : specToOptions(spec, target.defaults);
    setOptsBy((s) => ({ ...s, [target.id]: o }));
  };

  const enqueue = async (startNow = false) => {
    if (problem || "error" in built) return;
    setBusy(true);
    try {
      const jobs = await api.createJobs({
        operation: built,
        inputs: usable.map((f) => f.path),
        output: Object.keys(output).length ? { conflict: settings.conflict, same_as_source: settings.same_as_source, subfolder_by_type: settings.subfolder_by_type, ...output } : null,
        secret: secretMode ? secret.pw : null,
        start_now: startNow,
      });
      setSecret({ pw: "", confirm: "" });
      toast({
        kind: "success",
        title: t(startNow ? "op.started" : "op.queued", { n: jobs.length }),
        action: { label: t("nav.queue"), run: () => go("queue") },
      });
    } catch (e) {
      fail(e);
    } finally {
      setBusy(false);
    }
  };

  const savePreset = async () => {
    if (!presetName?.trim() || "error" in built) return;
    try {
      await api.savePreset({ name: presetName.trim(), category: cats[0] ?? module, operation: built, favorite: true });
      await refreshPresets();
      toast({ kind: "success", title: t("presets.saved") });
      setPresetName(null);
    } catch (e) {
      fail(e);
    }
  };

  return (
    <div className="flex flex-col gap-4">
      <header className="flex items-start gap-3">
        <div className="rounded-xl bg-accent/15 p-2.5 text-accent">{icon}</div>
        <div>
          <h1 className="text-xl font-semibold text-fg">{title}</h1>
          <p className="text-sm text-fg-muted">{subtitle}</p>
        </div>
      </header>
      {header}

      {goals.length > 0 && (
        <Card title={<span className="inline-flex items-center gap-2"><Sparkles className="size-4 text-accent" />{t("op.goals")}</span>}>
          <div className="flex flex-wrap gap-2">
            {goals.map((p) => (
              <button key={p.id} type="button" onClick={() => applyPreset(p.operation)} className="inline-flex items-center gap-1.5 rounded-full border border-line bg-surface-2 px-3 py-1.5 text-sm text-fg hover:border-accent">
                {p.favorite && !p.builtin && <Star className="size-3.5 text-warning" aria-hidden />}
                {p.name}
              </button>
            ))}
          </div>
        </Card>
      )}

      <div className="grid gap-4 xl:grid-cols-[minmax(0,1fr)_minmax(0,1.2fr)]">
        <div className="flex flex-col gap-4">
          {!action.noInputs && (
            <Card title={t("op.files")}>
              <FilePicker files={files} onChange={(f) => setSelection(module, f)} accept={accepted} extensions={extensions} orderable={action.orderable} />
              {files.length > 0 && usable.length < files.length && <p className="mt-2 text-xs text-warning">{t("op.someIgnored", { n: files.length - usable.length })}</p>}
            </Card>
          )}
          <Card title={t("op.action")}>
            <div role="radiogroup" aria-label={t("op.action")} className="grid gap-2 sm:grid-cols-2">
              {actions.map((a) => (
                <button
                  key={a.id}
                  type="button"
                  role="radio"
                  aria-checked={a.id === action.id}
                  onClick={() => setActionId(a.id)}
                  className={`flex items-start gap-2 rounded-lg border p-2.5 text-left transition-colors ${a.id === action.id ? "border-accent bg-accent/10" : "border-line bg-surface-2 hover:border-fg-subtle"}`}
                >
                  <span className={a.id === action.id ? "text-accent" : "text-fg-subtle"}>{a.icon}</span>
                  <span>
                    <span className="block text-sm font-medium text-fg">{t(a.label)}</span>
                    <span className="block text-xs text-fg-subtle">{t(a.description)}</span>
                  </span>
                </button>
              ))}
            </div>
          </Card>
        </div>

        <div className="flex flex-col gap-4">
          <Card title={t(action.label)}>
            <div className="flex flex-col gap-4">
              {missingTools.length > 0 && (
                <Notice tone="warning" title={t("op.missingTitle")}>
                  {t("op.missingTool", { tools: missingTools.join(", ") })} {t("op.seeSettings")}
                </Notice>
              )}
              {action.form ? action.form(opts, setOpts, { ...ctx, files: usable }) : <p className="text-sm text-fg-muted">{t("op.noOptions")}</p>}
              {secretMode && <SecretFields mode={secretMode} value={secret} onChange={setSecret} />}
              {action.extra?.(opts, setOpts, { ...ctx, files: usable })}
            </div>
          </Card>
          <Card title={t("output.title")}>
            <OutputOptions value={output} onChange={setOutput} />
          </Card>
          <div className="flex flex-wrap items-center justify-end gap-2">
            {problem && (
              <p className="mr-auto text-sm text-warning" role="status">
                {problem}
              </p>
            )}
            <Button variant="ghost" icon={<Save className="size-4" />} disabled={"error" in built} onClick={() => setPresetName("")}>
              {t("presets.saveAs")}
            </Button>
            <Button icon={<Play className="size-4" />} disabled={!!problem} busy={busy} onClick={() => enqueue(true)} title={t("op.convertNowHint")}>
              {t("op.convertNow")}
            </Button>
            <Button variant="primary" icon={<ListPlus className="size-4" />} disabled={!!problem} busy={busy} onClick={() => enqueue(false)} title={t("op.enqueueShortcut")} data-primary-action>
              {usable.length > 1 && !isCombining(built) ? t("op.enqueueMany", { n: usable.length }) : t("op.enqueue")}
            </Button>
          </div>
        </div>
      </div>

      <Modal
        title={t("presets.saveAs")}
        open={presetName !== null}
        onClose={() => setPresetName(null)}
        footer={
          <>
            <Button variant="ghost" onClick={() => setPresetName(null)}>
              {t("common.cancel")}
            </Button>
            <Button variant="primary" disabled={!presetName?.trim()} onClick={savePreset}>
              {t("common.save")}
            </Button>
          </>
        }
      >
        <TextInput label={t("presets.name")} value={presetName ?? ""} onChange={setPresetName} hint={t("presets.noSecrets")} />
      </Modal>
    </div>
  );
}

const COMBINING = new Set(["video_merge", "audio_merge", "images_to_video", "image_montage", "images_to_pdf", "pdf_merge", "archive_create", "image_icon"]);
export function isCombining(spec: OperationSpec | { error: string }): boolean {
  return "kind" in spec && COMBINING.has(spec.kind);
}

/** Atalho: devolve erro de validação traduzido. */
export function err(message: string): { error: string } {
  return { error: message };
}
