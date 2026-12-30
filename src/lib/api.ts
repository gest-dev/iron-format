// Camada fina e tipada sobre os comandos Tauri. Toda chamada passa por aqui
// para que testes possam simular o backend e para normalizar erros.
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AppError,
  AppInfo,
  ArchiveListing,
  AudioSource,
  CacheInfo,
  Capabilities,
  CdTrack,
  CreateJobsRequest,
  DiscStatus,
  HistoryQuery,
  InspectResult,
  Job,
  MediaReport,
  PdfInfo,
  Preset,
  PreviewResult,
  QueueSummary,
  RecordOptions,
  RecorderStatus,
  RemoteInfo,
  SavePresetRequest,
  Settings,
  TranscribeModel,
} from "../types/api";

export function isTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

/** Converte qualquer erro (AppError do backend, Error, string) em AppError. */
export function toAppError(e: unknown): AppError {
  if (e && typeof e === "object" && "message" in e && "code" in e) {
    return e as AppError;
  }
  if (e instanceof Error) return { code: "engine", message: e.message };
  return { code: "engine", message: String(e) };
}

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(cmd, args);
  } catch (e) {
    throw toAppError(e);
  }
}

export const api = {
  getCapabilities: (refresh = false) => call<Capabilities>("get_capabilities", { refresh }),
  appInfo: () => call<AppInfo>("app_info"),
  exportDiagnostics: () => call<string>("export_diagnostics"),
  inspectFiles: (paths: string[], options?: { recursive?: boolean; include_hidden?: boolean; probe?: boolean }) =>
    call<InspectResult>("inspect_files", { paths, options: options ?? null }),
  mediaInfo: (path: string) => call<MediaReport>("media_info", { path }),
  saveReport: (path: string, content: string) => call<void>("save_report", { path, content }),
  thumbnail: (path: string, size?: number) => call<string | null>("thumbnail", { path, size: size ?? null }),
  frameAt: (path: string, time: number, width?: number) => call<string>("frame_at", { path, time, width: width ?? null }),
  waveform: (path: string, width?: number, height?: number) =>
    call<string>("waveform", { path, width: width ?? null, height: height ?? null }),
  preparePreview: (path: string, start: number, seconds: number, convert?: Record<string, unknown>) =>
    call<PreviewResult>("prepare_preview", { path, start, seconds, convert: convert ?? null }),
  pdfInfo: (path: string) => call<PdfInfo>("pdf_info", { path }),
  archiveList: (path: string, password?: string) => call<ArchiveListing>("archive_list", { path, password: password ?? null }),

  createJobs: (request: CreateJobsRequest) => call<Job[]>("create_jobs", { request }),
  listJobs: () => call<Job[]>("list_jobs"),
  queueSummary: () => call<QueueSummary>("queue_summary"),
  startQueue: () => call<void>("start_queue"),
  startJob: (id: string) => call<Job>("start_job", { id }),
  startAllJobs: () => call<number>("start_all_jobs"),
  pauseQueue: () => call<void>("pause_queue"),
  cancelJob: (id: string) => call<void>("cancel_job", { id }),
  cancelAll: () => call<number>("cancel_all"),
  pauseJob: (id: string) => call<void>("pause_job", { id }),
  resumeJob: (id: string) => call<void>("resume_job", { id }),
  retryJob: (id: string, secret?: string) => call<Job>("retry_job", { id, secret: secret ?? null }),
  cloneJob: (id: string) => call<Job>("clone_job", { id }),
  reorderJobs: (ids: string[]) => call<void>("reorder_jobs", { ids }),

  listHistory: (query?: HistoryQuery) => call<Job[]>("list_history", { query: query ?? null }),
  deleteHistory: (id: string) => call<void>("delete_history", { id }),
  clearHistory: () => call<number>("clear_history"),
  getJobLogs: (id: string) => call<string>("get_job_logs", { id }),
  openOutput: (path: string, reveal = false) => call<void>("open_output", { path, reveal }),
  ensureOutputDir: () => call<string>("ensure_output_dir"),

  getSettings: () => call<Settings>("get_settings"),
  updateSettings: (settings: Settings) => call<Settings>("update_settings", { settings }),

  listPresets: () => call<Preset[]>("list_presets"),
  savePreset: (preset: SavePresetRequest) => call<Preset>("save_preset", { preset }),
  deletePreset: (id: string) => call<void>("delete_preset", { id }),
  exportPresets: (path: string) => call<number>("export_presets", { path }),
  importPresets: (path: string) => call<number>("import_presets", { path }),

  cacheInfo: () => call<CacheInfo>("cache_info"),
  clearCache: () => call<number>("clear_cache"),
  getLaunchFiles: () => call<string[]>("get_launch_files"),

  listDrives: () => call<DiscStatus>("list_drives"),
  cdToc: (device: string) => call<CdTrack[]>("cd_toc", { device }),
  dvdTitles: (path: string) => call<[number, number][]>("dvd_titles", { path }),

  downloadInfo: (url: string) => call<RemoteInfo>("download_info", { url }),

  transcribeModels: () => call<TranscribeModel[]>("transcribe_models"),

  audioSources: () => call<AudioSource[]>("audio_sources"),
  audioLevel: (source: string) => call<[number, number]>("audio_level", { source }),
  recordingStatus: () => call<RecorderStatus>("recording_status"),
  startRecording: (options: RecordOptions) => call<RecorderStatus>("start_recording", { options }),
  pauseRecording: () => call<RecorderStatus>("pause_recording"),
  resumeRecording: () => call<RecorderStatus>("resume_recording"),
  stopRecording: () => call<string>("stop_recording"),
  quitApp: (cancelJobs: boolean) => call<void>("quit_app", { cancelJobs }),
};

export type Api = typeof api;

export const events = {
  onJobUpdated: (cb: (job: Job) => void): Promise<UnlistenFn> => listen<Job>("job:updated", (e) => cb(e.payload)),
  onJobFinished: (cb: (job: Job) => void): Promise<UnlistenFn> => listen<Job>("job:finished", (e) => cb(e.payload)),
  onQueueUpdated: (cb: (s: QueueSummary) => void): Promise<UnlistenFn> =>
    listen<QueueSummary>("queue:updated", (e) => cb(e.payload)),
  onQueueDrained: (cb: (r: [number, number]) => void): Promise<UnlistenFn> =>
    listen<[number, number]>("queue:drained", (e) => cb(e.payload)),
  onCapabilities: (cb: (c: Capabilities) => void): Promise<UnlistenFn> =>
    listen<Capabilities>("capabilities:updated", (e) => cb(e.payload)),
  onCloseRequested: (cb: () => void): Promise<UnlistenFn> => listen("app:close-requested", () => cb()),
};

/** Diálogos nativos (plugin dialog). Retornam null quando o usuário cancela. */
export const dialogs = {
  async openFiles(opts: { multiple?: boolean; directory?: boolean; extensions?: string[]; title?: string } = {}) {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const r = await open({
      multiple: opts.multiple ?? true,
      directory: opts.directory ?? false,
      title: opts.title,
      filters: opts.extensions?.length ? [{ name: "Arquivos", extensions: opts.extensions }] : undefined,
    });
    if (r === null) return null;
    return Array.isArray(r) ? r : [r];
  },
  async openDir(title?: string) {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const r = await open({ directory: true, multiple: false, title });
    return typeof r === "string" ? r : null;
  },
  async saveFile(defaultPath: string, extensions: string[]) {
    const { save } = await import("@tauri-apps/plugin-dialog");
    return save({ defaultPath, filters: [{ name: extensions.join(", "), extensions }] });
  },
  async confirm(message: string, title = "IronFormat") {
    const { confirm } = await import("@tauri-apps/plugin-dialog");
    return confirm(message, { title, kind: "warning" });
  },
};

/** Arrastar e soltar nativo: o webview entrega caminhos reais dos arquivos. */
export async function onFileDrop(cb: (paths: string[]) => void, onHover?: (over: boolean) => void): Promise<UnlistenFn> {
  if (!isTauri()) return () => {};
  const { getCurrentWebview } = await import("@tauri-apps/api/webview");
  return getCurrentWebview().onDragDropEvent((e) => {
    const p = e.payload;
    if (p.type === "over" || p.type === "enter") onHover?.(true);
    else if (p.type === "leave") onHover?.(false);
    else if (p.type === "drop") {
      onHover?.(false);
      cb(p.paths);
    }
  });
}

/** URL servida pelo protocolo asset (restrito ao cache de prévias). */
export async function assetUrl(path: string): Promise<string> {
  const { convertFileSrc } = await import("@tauri-apps/api/core");
  return convertFileSrc(path);
}
