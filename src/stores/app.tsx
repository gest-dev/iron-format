// Estado global da interface: configurações, capacidades, fila e navegação.
// O backend é a fonte da verdade; aqui só mantemos espelhos atualizados por eventos.
import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { api, events, isTauri, toAppError } from "../lib/api";
import type { AppError, AppInfo, Capabilities, FileEntry, Job, Preset, QueueSummary, Settings } from "../types/api";

export type Page =
  | "home"
  | "video"
  | "audio"
  | "images"
  | "documents"
  | "archives"
  | "discs"
  | "recorder"
  | "downloads"
  | "inspector"
  | "queue"
  | "history"
  | "presets"
  | "settings";

export type Toast = { id: number; kind: "info" | "success" | "error"; title: string; detail?: string; action?: { label: string; run: () => void } };

export const DEFAULT_SETTINGS: Settings = {
  version: 1,
  language: "pt-BR",
  theme: "dark",
  output_dir: "",
  same_as_source: false,
  subfolder_by_type: false,
  conflict: "rename",
  suffix: "",
  max_parallel: 2,
  hw: "auto",
  hw_fallback_cpu: true,
  preserve_metadata: true,
  notify_job: false,
  notify_queue: true,
  keep_history: true,
  history_store_paths: true,
  thumbnail_cache_mb: 256,
  reduce_motion: false,
  font_scale: 1,
  advanced_mode: false,
  first_run_done: true,
  downloads_enabled: false,
  ask_on_close_with_jobs: true,
};

interface AppStore {
  page: Page;
  go: (p: Page) => void;
  settings: Settings;
  saveSettings: (patch: Partial<Settings>) => Promise<void>;
  caps: Capabilities | null;
  refreshCaps: () => Promise<void>;
  info: AppInfo | null;
  jobs: Job[];
  summary: QueueSummary | null;
  refreshJobs: () => Promise<void>;
  presets: Preset[];
  refreshPresets: () => Promise<void>;
  selection: Record<string, FileEntry[]>;
  setSelection: (module: string, files: FileEntry[]) => void;
  /** Ação sugerida ao abrir um módulo (atalhos da tela inicial). */
  actionHint: Record<string, string>;
  setActionHint: (module: string, action: string) => void;
  toasts: Toast[];
  toast: (t: Omit<Toast, "id">) => void;
  dismiss: (id: number) => void;
  fail: (e: unknown) => AppError;
  closeRequested: boolean;
  setCloseRequested: (v: boolean) => void;
  loaded: boolean;
}

const Ctx = createContext<AppStore | null>(null);

export function useApp(): AppStore {
  const v = useContext(Ctx);
  if (!v) throw new Error("useApp fora do AppProvider");
  return v;
}

/** Mescla um job atualizado na lista, mantendo a ordem por posição. */
export function mergeJob(list: Job[], job: Job): Job[] {
  const i = list.findIndex((j) => j.id === job.id);
  const next = i >= 0 ? list.map((j) => (j.id === job.id ? job : j)) : [...list, job];
  return next.sort((a, b) => a.position - b.position);
}

export function AppProvider({ children }: { children: ReactNode }) {
  const [page, setPage] = useState<Page>("home");
  const [settings, setSettings] = useState<Settings>(DEFAULT_SETTINGS);
  const [caps, setCaps] = useState<Capabilities | null>(null);
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [jobs, setJobs] = useState<Job[]>([]);
  const [summary, setSummary] = useState<QueueSummary | null>(null);
  const [presets, setPresets] = useState<Preset[]>([]);
  const [selection, setSel] = useState<Record<string, FileEntry[]>>({});
  const [actionHint, setHints] = useState<Record<string, string>>({});
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [closeRequested, setCloseRequested] = useState(false);
  const [loaded, setLoaded] = useState(false);
  const toastId = useRef(0);

  const dismiss = useCallback((id: number) => setToasts((t) => t.filter((x) => x.id !== id)), []);
  const toast = useCallback(
    (t: Omit<Toast, "id">) => {
      const id = ++toastId.current;
      setToasts((list) => [...list.slice(-4), { ...t, id }]);
      window.setTimeout(() => dismiss(id), t.kind === "error" ? 9000 : 5000);
    },
    [dismiss],
  );
  const fail = useCallback(
    (e: unknown) => {
      const err = toAppError(e);
      toast({ kind: "error", title: err.message, detail: err.hint ?? undefined });
      return err;
    },
    [toast],
  );

  const refreshJobs = useCallback(async () => {
    const [j, s] = await Promise.all([api.listJobs(), api.queueSummary()]);
    setJobs(j.sort((a, b) => a.position - b.position));
    setSummary(s);
  }, []);
  const refreshPresets = useCallback(async () => setPresets(await api.listPresets()), []);
  const refreshCaps = useCallback(async () => setCaps(await api.getCapabilities(true)), []);

  const saveSettings = useCallback(
    async (patch: Partial<Settings>) => {
      const next = { ...settings, ...patch };
      setSettings(next);
      try {
        setSettings(await api.updateSettings(next));
      } catch (e) {
        fail(e);
      }
    },
    [settings, fail],
  );

  const setSelection = useCallback((module: string, files: FileEntry[]) => setSel((s) => ({ ...s, [module]: files })), []);
  const setActionHint = useCallback((module: string, action: string) => setHints((h) => ({ ...h, [module]: `${action}|${Date.now()}` })), []);

  useEffect(() => {
    if (!isTauri()) {
      setLoaded(true);
      return;
    }
    let alive = true;
    const unsubs: Array<Promise<() => void>> = [];
    (async () => {
      try {
        const [s, c, i] = await Promise.all([api.getSettings(), api.getCapabilities(), api.appInfo()]);
        if (!alive) return;
        setSettings(s);
        setCaps(c);
        setInfo(i);
        await Promise.all([refreshJobs(), refreshPresets()]);
      } catch (e) {
        fail(e);
      } finally {
        if (alive) setLoaded(true);
      }
    })();
    unsubs.push(events.onJobUpdated((j) => setJobs((l) => mergeJob(l, j))));
    unsubs.push(events.onJobFinished((j) => setJobs((l) => mergeJob(l, j))));
    unsubs.push(events.onQueueUpdated(setSummary));
    unsubs.push(events.onCapabilities(setCaps));
    unsubs.push(events.onCloseRequested(() => setCloseRequested(true)));
    return () => {
      alive = false;
      unsubs.forEach((u) => u.then((f) => f()).catch(() => {}));
    };
  }, [fail, refreshJobs, refreshPresets]);

  const value = useMemo<AppStore>(
    () => ({
      page,
      go: setPage,
      settings,
      saveSettings,
      caps,
      refreshCaps,
      info,
      jobs,
      summary,
      refreshJobs,
      presets,
      refreshPresets,
      selection,
      setSelection,
      actionHint,
      setActionHint,
      toasts,
      toast,
      dismiss,
      fail,
      closeRequested,
      setCloseRequested,
      loaded,
    }),
    [page, settings, saveSettings, caps, refreshCaps, info, jobs, summary, refreshJobs, presets, refreshPresets, selection, setSelection, actionHint, setActionHint, toasts, toast, dismiss, fail, closeRequested, loaded],
  );
  return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
}

/** Ferramenta disponível? (null enquanto a detecção não terminou) */
export function useTool(id: string): boolean | null {
  const { caps } = useApp();
  if (!caps || !caps.ready) return null;
  return caps.tools.some((t) => t.id === id && t.available);
}
