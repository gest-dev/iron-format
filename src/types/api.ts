// Tipos espelhando o contrato serializado pelo backend Rust (src-tauri/src).
// Opções de operação são enviadas parcialmente: o backend aplica os padrões (serde default).

export type JobStatus =
  | "pending"
  | "running"
  | "pausing"
  | "paused"
  | "cancelling"
  | "completed"
  | "failed"
  | "cancelled"
  | "interrupted"
  | "blocked";

export const ACTIVE_STATUSES: JobStatus[] = ["pending", "running", "pausing", "paused", "cancelling"];
export const FINAL_STATUSES: JobStatus[] = ["completed", "failed", "cancelled", "interrupted"];

export type ErrorCode =
  | "invalid"
  | "not_found"
  | "missing_engine"
  | "unsupported"
  | "engine"
  | "io"
  | "database"
  | "conflict"
  | "no_space"
  | "cancelled"
  | "permission";

export interface AppError {
  code: ErrorCode;
  message: string;
  hint?: string | null;
}

export type ConflictPolicy = "rename" | "skip" | "overwrite";
export type HwAccel = "auto" | "cpu" | "vaapi" | "nvenc" | "qsv";
export type FitMode = "fit" | "pad" | "crop" | "stretch";

export interface OutputPolicy {
  dir?: string | null;
  same_as_source?: boolean;
  conflict?: ConflictPolicy;
  suffix?: string;
  subfolder_by_type?: boolean;
}

export type SplitMode =
  | { mode: "duration"; seconds: number }
  | { mode: "parts"; count: number }
  | { mode: "ranges"; ranges: [number, number][] }
  | { mode: "size"; megabytes: number };

export type FramesMode =
  | { mode: "every"; seconds: number; format: string }
  | { mode: "at"; time: number; format: string }
  | { mode: "contact_sheet"; columns: number; rows: number; width: number };

type Opts = Record<string, unknown>;

/** União discriminada por `kind` (snake_case), igual ao enum OperationSpec do Rust. */
export type OperationSpec =
  | ({ kind: "video_convert" } & Opts)
  | ({ kind: "video_trim" } & Opts)
  | ({ kind: "video_split"; exact?: boolean } & SplitMode)
  | ({ kind: "video_merge" } & Opts)
  | ({ kind: "video_edit" } & Opts)
  | ({ kind: "video_extract_audio" } & Opts)
  | ({ kind: "video_remove_audio" } & Opts)
  | ({ kind: "video_replace_audio" } & Opts)
  | ({ kind: "video_subtitles" } & Opts)
  | ({ kind: "video_extract_subtitles" } & Opts)
  | ({ kind: "video_to_gif" } & Opts)
  | ({ kind: "video_frames" } & FramesMode)
  | ({ kind: "video_remux" } & Opts)
  | ({ kind: "video_repair" } & Opts)
  | ({ kind: "video_hls" } & Opts)
  | ({ kind: "images_to_video" } & Opts)
  | ({ kind: "audio_convert" } & Opts)
  | ({ kind: "audio_trim" } & Opts)
  | ({ kind: "audio_split"; exact?: boolean } & SplitMode)
  | ({ kind: "audio_merge" } & Opts)
  | ({ kind: "audio_tags" } & Opts)
  | ({ kind: "transcribe" } & Opts)
  | ({ kind: "image_convert" } & Opts)
  | ({ kind: "image_icon" } & Opts)
  | ({ kind: "image_montage" } & Opts)
  | ({ kind: "images_to_pdf" } & Opts)
  | ({ kind: "pdf_merge" } & Opts)
  | ({ kind: "pdf_split" } & Opts)
  | ({ kind: "pdf_extract_pages" } & Opts)
  | ({ kind: "pdf_delete_pages" } & Opts)
  | ({ kind: "pdf_rotate" } & Opts)
  | ({ kind: "pdf_to_images" } & Opts)
  | ({ kind: "pdf_to_text" } & Opts)
  | ({ kind: "pdf_to_html" } & Opts)
  | ({ kind: "pdf_extract_images" } & Opts)
  | ({ kind: "pdf_to_office" } & Opts)
  | ({ kind: "pdf_compress" } & Opts)
  | ({ kind: "pdf_protect" } & Opts)
  | ({ kind: "pdf_unlock" } & Opts)
  | ({ kind: "pdf_watermark" } & Opts)
  | ({ kind: "pdf_page_numbers" } & Opts)
  | ({ kind: "pdf_metadata" } & Opts)
  | ({ kind: "ocr" } & Opts)
  | ({ kind: "office_convert" } & Opts)
  | ({ kind: "archive_create" } & Opts)
  | ({ kind: "archive_extract" } & Opts)
  | ({ kind: "archive_test" } & Opts)
  | ({ kind: "cd_rip" } & Opts)
  | ({ kind: "dvd_convert" } & Opts)
  | ({ kind: "download" } & Opts)
  | ({ kind: "screen_record" } & Opts);

export type OperationKind = OperationSpec["kind"];

export interface JobError {
  code: string;
  message: string;
  hint?: string | null;
}

export interface Job {
  id: string;
  batch_id?: string | null;
  position: number;
  status: JobStatus;
  label: string;
  operation: OperationSpec;
  spec_version: number;
  inputs: string[];
  output: OutputPolicy;
  progress?: number | null;
  stage?: string | null;
  speed?: number | null;
  eta_secs?: number | null;
  message?: string | null;
  error?: JobError | null;
  artifacts: string[];
  notes: string[];
  created_at: string;
  started_at?: string | null;
  finished_at?: string | null;
  bytes_in?: number | null;
  bytes_out?: number | null;
  uses_network: boolean;
  needs_secret: boolean;
  /** Aguardando o usuário iniciar (só em pending). */
  held: boolean;
}

export interface QueueSummary {
  paused: boolean;
  running: number;
  pending: number;
  blocked: number;
  held: number;
  max_parallel: number;
}

export interface CreateJobsRequest {
  operation: OperationSpec;
  inputs: string[];
  output?: OutputPolicy | null;
  secret?: string | null;
  label?: string | null;
  /** true = "Converter agora"; padrão: aguarda o usuário iniciar na fila. */
  start_now?: boolean;
}

export interface Settings {
  version: number;
  language: string;
  theme: string;
  output_dir: string;
  same_as_source: boolean;
  subfolder_by_type: boolean;
  conflict: ConflictPolicy;
  suffix: string;
  max_parallel: number;
  hw: HwAccel;
  hw_fallback_cpu: boolean;
  preserve_metadata: boolean;
  notify_job: boolean;
  notify_queue: boolean;
  keep_history: boolean;
  history_store_paths: boolean;
  thumbnail_cache_mb: number;
  reduce_motion: boolean;
  font_scale: number;
  advanced_mode: boolean;
  first_run_done: boolean;
  downloads_enabled: boolean;
  ask_on_close_with_jobs: boolean;
}

export interface Preset {
  id: string;
  name: string;
  category: string;
  operation: OperationSpec;
  favorite: boolean;
  builtin: boolean;
  created_at: string;
}

export interface ToolInfo {
  id: string;
  name: string;
  path?: string | null;
  version?: string | null;
  available: boolean;
  level: "essential" | "optional";
  package: string;
  modules: string[];
  purpose: string;
}

export interface HwBackend {
  id: string;
  label: string;
  advertised: string[];
  verified: string[];
  device?: string | null;
  reason?: string | null;
}

export interface CodecSupport {
  id: string;
  label: string;
  available: boolean;
  encoder?: string | null;
}

export interface FormatSupport {
  id: string;
  label: string;
  writable: boolean;
  reason?: string | null;
  note?: string | null;
  lossless: boolean;
  codecs: CodecSupport[];
  audio_codecs: CodecSupport[];
}

export interface ImageFormatSupport {
  id: string;
  label: string;
  read: boolean;
  write: boolean;
  alpha: boolean;
  animation: boolean;
}

export interface RecorderCaps {
  x11_capture: boolean;
  portal_screencast: boolean;
  gst_pipewiresrc: boolean;
  gst_encoders: string[];
  pulse_audio: boolean;
  reason?: string | null;
}

export interface TranscribeModel {
  id: string;
  size: number;
  installed: boolean;
}

export interface Capabilities {
  ready: boolean;
  app_version: string;
  os: { pretty_name: string; version_id: string; arch: string };
  session: { session_type: string; wayland: boolean; x11_display?: string | null; desktop?: string | null };
  tools: ToolInfo[];
  ffmpeg?: { version: string; encoders: string[]; filters: string[]; muxers: string[]; hwaccels: string[] } | null;
  hw: HwBackend[];
  video_containers: FormatSupport[];
  audio_formats: FormatSupport[];
  image_formats: ImageFormatSupport[];
  tesseract_languages: string[];
  office_available: boolean;
  optical_drives: string[];
  recorder: RecorderCaps;
  essential_ok: boolean;
  problems: string[];
}

export interface AppInfo {
  name: string;
  version: string;
  arch: string;
  build: string;
  schema: number;
  data_dir: string;
  config_dir: string;
  cache_dir: string;
}

export type Category = "video" | "audio" | "image" | "document" | "pdf" | "archive" | "subtitle" | "other";

export interface FileEntry {
  path: string;
  name: string;
  ext: string;
  size: number;
  category: Category | string;
  duration?: number | null;
  width?: number | null;
  height?: number | null;
  video_codec?: string | null;
  audio_codec?: string | null;
  audio_tracks: number;
  subtitle_tracks: number;
  pages?: number | null;
}

export interface InspectResult {
  files: FileEntry[];
  skipped: [string, string][];
  hidden_skipped: number;
  folders_found: number;
}

export interface StreamInfo {
  index: number;
  kind: string;
  codec: string;
  codec_long: string;
  profile?: string | null;
  width?: number | null;
  height?: number | null;
  fps?: number | null;
  pix_fmt?: string | null;
  channels?: number | null;
  channel_layout?: string | null;
  sample_rate?: number | null;
  bit_rate?: number | null;
  language?: string | null;
  title?: string | null;
  default: boolean;
  bitmap_subtitle: boolean;
  attached_pic: boolean;
  rotation?: number | null;
}

export interface MediaInfo {
  format_name: string;
  format_long: string;
  duration?: number | null;
  size?: number | null;
  bit_rate?: number | null;
  streams: StreamInfo[];
  chapters: number;
  tags: Record<string, unknown>;
}

export interface PdfInfo {
  pages: number;
  encrypted: boolean;
  title?: string | null;
  author?: string | null;
  producer?: string | null;
  page_size?: string | null;
  pdf_version?: string | null;
  has_text?: boolean | null;
  signed: boolean;
  page_sizes: [number, number][];
}

export interface ArchiveEntry {
  path: string;
  size: number;
  is_dir: boolean;
  is_link: boolean;
  link_target?: string | null;
  encrypted: boolean;
}

export interface ArchiveListing {
  format: string;
  entries: ArchiveEntry[];
  total_size: number;
  encrypted: boolean;
  warnings: string[];
  tool: string;
}

export interface MediaReport {
  category: string;
  media?: MediaInfo | null;
  raw?: unknown;
  pdf?: PdfInfo | null;
  archive?: ArchiveListing | null;
  exif?: Record<string, unknown> | null;
  size: number;
}

export interface PreviewResult {
  path: string;
  seconds: number;
  sample_bytes?: number | null;
  estimated_total_bytes?: number | null;
  representative: boolean;
  note?: string | null;
}

export interface CacheInfo {
  bytes: number;
  history_entries: number;
}

export interface DriveInfo {
  device: string;
  readable: boolean;
  reason?: string | null;
}

export interface DiscStatus {
  drives: DriveInfo[];
  cdparanoia: boolean;
}

export interface CdTrack {
  number: number;
  seconds: number;
}

export interface RemoteFormat {
  id: string;
  ext: string;
  resolution?: string | null;
  vcodec?: string | null;
  acodec?: string | null;
  filesize?: number | null;
  note?: string | null;
}

export interface RemoteInfo {
  title: string;
  uploader?: string | null;
  duration?: number | null;
  webpage_url: string;
  is_playlist: boolean;
  entries: number;
  formats: RemoteFormat[];
  subtitles: string[];
}

export interface AudioSource {
  name: string;
  description: string;
  monitor: boolean;
}

export interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface RecordOptions {
  source: "screen" | "region";
  region?: Rect | null;
  fps: number;
  quality: number;
  mic?: string | null;
  system_audio: boolean;
  /** null = todas as saídas; ou o nome de um monitor. */
  system_source?: string | null;
  container: "mkv" | "mp4";
  max_seconds?: number | null;
  output_dir?: string | null;
  show_cursor: boolean;
}

export interface RecorderStatus {
  state: "idle" | "recording" | "paused" | "finishing" | string;
  elapsed: number;
  segments: number;
  backend?: string | null;
  free_bytes?: number | null;
  limit_reached: boolean;
  last_output?: string | null;
  error?: string | null;
}

export interface HistoryQuery {
  text: string;
  status?: string | null;
  kind_prefix?: string | null;
  limit?: number | null;
}

export interface SavePresetRequest {
  id?: string | null;
  name: string;
  category: string;
  operation: OperationSpec;
  favorite: boolean;
}
