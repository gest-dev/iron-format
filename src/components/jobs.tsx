// Representação de tarefas (fila e histórico).
import { useEffect, useState, type ReactNode } from "react";
import { AlertTriangle, CheckCircle2, ChevronDown, ChevronUp, CircleSlash, Copy, FileText, FolderOpen, Loader2, Pause, Play, RotateCcw, Square, Clock, Ban, ExternalLink, Trash2, Lock, Globe } from "lucide-react";
import { api } from "../lib/api";
import { baseName, formatBytes, formatDate, formatEta } from "../lib/format";
import { useI18n, type TKey } from "../i18n";
import { useApp } from "../stores/app";
import type { Job, JobStatus } from "../types/api";
import { Badge, Button, IconButton, Modal, Progress, TextInput } from "./ui";

export const STATUS_TONE: Record<JobStatus, "neutral" | "accent" | "success" | "warning" | "danger"> = {
  pending: "neutral",
  running: "accent",
  pausing: "warning",
  paused: "warning",
  cancelling: "warning",
  completed: "success",
  failed: "danger",
  cancelled: "neutral",
  interrupted: "warning",
  blocked: "warning",
};

const STATUS_ICON: Record<JobStatus, ReactNode> = {
  pending: <Clock className="size-3.5" aria-hidden />,
  running: <Loader2 className="size-3.5 animate-spin" aria-hidden />,
  pausing: <Pause className="size-3.5" aria-hidden />,
  paused: <Pause className="size-3.5" aria-hidden />,
  cancelling: <Loader2 className="size-3.5 animate-spin" aria-hidden />,
  completed: <CheckCircle2 className="size-3.5" aria-hidden />,
  failed: <AlertTriangle className="size-3.5" aria-hidden />,
  cancelled: <CircleSlash className="size-3.5" aria-hidden />,
  interrupted: <AlertTriangle className="size-3.5" aria-hidden />,
  blocked: <Ban className="size-3.5" aria-hidden />,
};

export function StatusBadge({ status }: { status: JobStatus }) {
  const { t } = useI18n();
  return (
    <Badge tone={STATUS_TONE[status]}>
      {STATUS_ICON[status]}
      {t(`status.${status}` as TKey)}
    </Badge>
  );
}

export function opLabel(kind: string, t: (k: TKey) => string): string {
  const k = `kind.${kind}` as TKey;
  const v = t(k);
  return v === k ? kind : v;
}

function LogModal({ job, onClose }: { job: Job; onClose: () => void }) {
  const { t } = useI18n();
  const [log, setLog] = useState<string | null>(null);
  useEffect(() => {
    api
      .getJobLogs(job.id)
      .then(setLog)
      .catch((e) => setLog(String((e as { message?: string }).message ?? e)));
  }, [job.id]);
  return (
    <Modal title={t("job.logs")} open onClose={onClose} wide footer={<Button onClick={() => log && navigator.clipboard?.writeText(log)} icon={<Copy className="size-4" />}>{t("common.copy")}</Button>}>
      <pre className="selectable max-h-[60vh] overflow-auto whitespace-pre-wrap rounded bg-ink p-3 font-mono text-xs text-fg-muted">{log ?? "…"}</pre>
      <p className="mt-2 text-xs text-fg-subtle">{t("job.logsRedacted")}</p>
    </Modal>
  );
}

function RetryModal({ job, onClose }: { job: Job; onClose: () => void }) {
  const { t } = useI18n();
  const { fail, refreshJobs } = useApp();
  const [pw, setPw] = useState("");
  return (
    <Modal
      title={t("job.retry")}
      open
      onClose={onClose}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            {t("common.cancel")}
          </Button>
          <Button
            variant="primary"
            disabled={!pw}
            onClick={async () => {
              try {
                await api.retryJob(job.id, pw);
                await refreshJobs();
                onClose();
              } catch (e) {
                fail(e);
              }
            }}
          >
            {t("job.retry")}
          </Button>
        </>
      }
    >
      <p className="mb-3 text-sm text-fg-muted">{t("job.needSecretAgain")}</p>
      <TextInput type="password" label={t("secret.password")} value={pw} onChange={setPw} />
    </Modal>
  );
}

export function JobRow({ job, history, onMove }: { job: Job; history?: boolean; onMove?: (d: -1 | 1) => void }) {
  const { t, locale } = useI18n();
  const { fail, refreshJobs, toast } = useApp();
  const [open, setOpen] = useState(false);
  const [logs, setLogs] = useState(false);
  const [retry, setRetry] = useState(false);
  const act = async (f: () => Promise<unknown>) => {
    try {
      await f();
      await refreshJobs();
    } catch (e) {
      fail(e);
    }
  };
  const s = job.status;
  const active = s === "running" || s === "pausing" || s === "cancelling";
  const doRetry = () => (job.needs_secret ? setRetry(true) : act(() => api.retryJob(job.id)));
  const pct = job.progress !== null && job.progress !== undefined ? Math.round(job.progress * 100) : null;
  return (
    <li className="rounded-lg border border-line bg-surface px-3 py-2.5">
      <div className="flex items-center gap-3">
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-2">
            <p className="truncate text-sm font-medium text-fg" title={job.inputs.join("\n")}>
              {job.label}
            </p>
            <StatusBadge status={s} />
            {s === "pending" && job.held && <span className="rounded-full bg-accent/15 px-2 py-0.5 text-xs font-medium text-accent">{t("job.held")}</span>}
            <span className="text-xs text-fg-subtle">{opLabel(job.operation.kind, t)}</span>
            {job.needs_secret && <Lock className="size-3.5 text-fg-subtle" aria-label={t("job.secret")} />}
            {job.uses_network && <Globe className="size-3.5 text-fg-subtle" aria-label={t("job.network")} />}
          </div>
          {(active || s === "paused") && (
            <div className="mt-2 flex items-center gap-3">
              <Progress value={job.progress} label={job.label} />
              <span className="w-28 shrink-0 text-right text-xs tabular-nums text-fg-subtle">
                {pct !== null ? `${pct}%` : "…"} {job.eta_secs ? `· ${formatEta(job.eta_secs)}` : ""}
              </span>
            </div>
          )}
          {(active || s === "paused") && job.stage && <p className="mt-1 text-xs text-fg-subtle">{job.stage}{job.speed ? ` · ${job.speed.toFixed(2)}×` : ""}</p>}
          {s === "failed" && job.error && (
            <p className="mt-1 text-xs text-danger">
              {job.error.message}
              {job.error.hint && <span className="block text-fg-subtle">{job.error.hint}</span>}
            </p>
          )}
          {s === "blocked" && <p className="mt-1 text-xs text-warning">{t("job.blockedHint")}</p>}
          {s === "interrupted" && <p className="mt-1 text-xs text-warning">{t("job.interruptedHint")}</p>}
          {s === "completed" && job.notes.length > 0 && <p className="mt-1 text-xs text-fg-subtle">{job.notes[0]}</p>}
        </div>
        <div className="flex shrink-0 items-center gap-0.5">
          {onMove && s === "pending" && (
            <>
              <IconButton label={t("common.moveUp")} icon={<ChevronUp className="size-4" />} onClick={() => onMove(-1)} />
              <IconButton label={t("common.moveDown")} icon={<ChevronDown className="size-4" />} onClick={() => onMove(1)} />
            </>
          )}
          {s === "pending" && job.held && <IconButton label={t("job.start")} icon={<Play className="size-4 text-accent" />} onClick={() => act(() => api.startJob(job.id))} />}
          {s === "running" && <IconButton label={t("common.pause")} icon={<Pause className="size-4" />} onClick={() => act(() => api.pauseJob(job.id))} />}
          {s === "paused" && <IconButton label={t("common.resume")} icon={<Play className="size-4" />} onClick={() => act(() => api.resumeJob(job.id))} />}
          {["pending", "running", "paused", "blocked"].includes(s) && <IconButton label={t("common.cancel")} icon={<Square className="size-4" />} onClick={() => act(() => api.cancelJob(job.id))} />}
          {["failed", "cancelled", "interrupted", "blocked"].includes(s) && <IconButton label={t("job.retry")} icon={<RotateCcw className="size-4" />} onClick={doRetry} />}
          {s === "completed" && job.artifacts[0] && (
            <>
              <IconButton label={t("common.open")} icon={<ExternalLink className="size-4" />} onClick={() => api.openOutput(job.artifacts[0]!).catch(fail)} />
              <IconButton label={t("job.showFolder")} icon={<FolderOpen className="size-4" />} onClick={() => api.openOutput(job.artifacts[0]!, true).catch(fail)} />
            </>
          )}
          {history && job.operation.kind !== "screen_record" && (
            <IconButton
              label={t("job.again")}
              icon={<Copy className="size-4" />}
              onClick={() =>
                act(async () => {
                  await api.cloneJob(job.id);
                  toast({ kind: "success", title: t("op.queued", { n: 1 }) });
                })
              }
            />
          )}
          {history && <IconButton label={t("common.remove")} icon={<Trash2 className="size-4" />} onClick={() => act(() => api.deleteHistory(job.id))} />}
          <IconButton label={open ? t("common.less") : t("common.details")} icon={open ? <ChevronUp className="size-4" /> : <ChevronDown className="size-4" />} onClick={() => setOpen(!open)} aria-expanded={open} />
        </div>
      </div>
      {open && (
        <div className="mt-3 grid gap-1 border-t border-line pt-3 text-xs text-fg-muted">
          <p>
            <span className="text-fg-subtle">{t("job.created")}:</span> {formatDate(job.created_at, locale)}
            {job.finished_at && (
              <>
                {" · "}
                <span className="text-fg-subtle">{t("job.finished")}:</span> {formatDate(job.finished_at, locale)}
              </>
            )}
          </p>
          {job.inputs.length > 0 && (
            <p className="selectable truncate">
              <span className="text-fg-subtle">{t("job.inputs")}:</span> {job.inputs.map(baseName).join(", ")}
            </p>
          )}
          {job.artifacts.length > 0 && (
            <p className="selectable">
              <span className="text-fg-subtle">{t("job.outputs")}:</span> {job.artifacts.map(baseName).join(", ")}
            </p>
          )}
          {(job.bytes_in || job.bytes_out) && (
            <p>
              {formatBytes(job.bytes_in, locale)} → {formatBytes(job.bytes_out, locale)}
              {job.bytes_in && job.bytes_out ? ` (${job.bytes_out <= job.bytes_in ? "−" : "+"}${Math.abs(Math.round((1 - job.bytes_out / job.bytes_in) * 100))}%)` : ""}
            </p>
          )}
          {job.notes.map((n) => (
            <p key={n}>• {n}</p>
          ))}
          <div className="mt-1">
            <Button variant="ghost" icon={<FileText className="size-4" />} onClick={() => setLogs(true)}>
              {t("job.logs")}
            </Button>
          </div>
        </div>
      )}
      {logs && <LogModal job={job} onClose={() => setLogs(false)} />}
      {retry && <RetryModal job={job} onClose={() => setRetry(false)} />}
    </li>
  );
}
