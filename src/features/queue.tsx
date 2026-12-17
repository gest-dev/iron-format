import { useCallback, useEffect, useMemo, useState } from "react";
import { History, ListChecks, ListX, Pause, Play, PlayCircle, Search } from "lucide-react";
import { api } from "../lib/api";
import { useI18n } from "../i18n";
import { useApp } from "../stores/app";
import { JobRow } from "../components/jobs";
import { Button, Card, Empty, Select, TextInput } from "../components/ui";
import type { Job } from "../types/api";

export function QueuePage() {
  const { t } = useI18n();
  const { jobs, summary, fail, refreshJobs, go } = useApp();
  const active = useMemo(() => jobs.filter((j) => ["pending", "running", "pausing", "paused", "cancelling", "blocked"].includes(j.status)), [jobs]);
  const recent = useMemo(
    () => jobs.filter((j) => ["completed", "failed", "cancelled", "interrupted"].includes(j.status)).sort((a, b) => (b.finished_at ?? "").localeCompare(a.finished_at ?? "")).slice(0, 10),
    [jobs],
  );
  const pending = active.filter((j) => j.status === "pending");

  const move = async (job: Job, d: -1 | 1) => {
    const ids = pending.map((j) => j.id);
    const i = ids.indexOf(job.id);
    const k = i + d;
    if (i < 0 || k < 0 || k >= ids.length) return;
    [ids[i], ids[k]] = [ids[k]!, ids[i]!];
    try {
      await api.reorderJobs(ids);
      await refreshJobs();
    } catch (e) {
      fail(e);
    }
  };
  const run = async (f: () => Promise<unknown>) => {
    try {
      await f();
      await refreshJobs();
    } catch (e) {
      fail(e);
    }
  };

  return (
    <div className="flex flex-col gap-4">
      <header className="flex flex-wrap items-center gap-3">
        <div className="rounded-xl bg-accent/15 p-2.5 text-accent">
          <ListChecks className="size-5" />
        </div>
        <div className="flex-1">
          <h1 className="text-xl font-semibold">{t("nav.queue")}</h1>
          <p className="text-sm text-fg-muted" aria-live="polite">
            {summary ? t("queue.summary", { running: summary.running, pending: summary.pending, max: summary.max_parallel }) : "…"}
            {summary?.paused && ` · ${t("queue.paused")}`}
          </p>
        </div>
        {(summary?.held ?? 0) > 0 && (
          <Button variant="primary" icon={<PlayCircle className="size-4" />} onClick={() => run(api.startAllJobs)}>
            {t("queue.startAll", { n: summary!.held })}
          </Button>
        )}
        {summary?.paused ? (
          <Button variant="primary" icon={<Play className="size-4" />} onClick={() => run(api.startQueue)}>
            {t("queue.start")}
          </Button>
        ) : (
          <Button icon={<Pause className="size-4" />} onClick={() => run(api.pauseQueue)}>
            {t("queue.pause")}
          </Button>
        )}
        <Button variant="danger" icon={<ListX className="size-4" />} disabled={!active.length} onClick={() => run(api.cancelAll)}>
          {t("queue.cancelAll")}
        </Button>
      </header>
      {summary?.paused && <p className="text-sm text-warning">{t("queue.pausedHint")}</p>}
      {(summary?.held ?? 0) > 0 && <p className="text-sm text-fg-muted">{t("queue.heldHint")}</p>}
      <Card title={t("queue.active", { n: active.length })}>
        {active.length === 0 ? (
          <Empty icon={<ListChecks className="size-10" />} title={t("queue.empty")}>
            <Button variant="ghost" onClick={() => go("home")}>
              {t("queue.emptyAction")}
            </Button>
          </Empty>
        ) : (
          <ul className="flex flex-col gap-2">
            {active.map((j) => (
              <JobRow key={j.id} job={j} onMove={(d) => move(j, d)} />
            ))}
          </ul>
        )}
      </Card>
      {recent.length > 0 && (
        <Card title={t("queue.recent")} actions={<Button variant="ghost" icon={<History className="size-4" />} onClick={() => go("history")}>{t("nav.history")}</Button>}>
          <ul className="flex flex-col gap-2">
            {recent.map((j) => (
              <JobRow key={j.id} job={j} />
            ))}
          </ul>
        </Card>
      )}
    </div>
  );
}

export function HistoryPage() {
  const { t } = useI18n();
  const { fail, jobs } = useApp();
  const [text, setText] = useState("");
  const [status, setStatus] = useState("");
  const [kind, setKind] = useState("");
  const [items, setItems] = useState<Job[]>([]);

  const load = useCallback(async () => {
    try {
      setItems(await api.listHistory({ text, status: status || null, kind_prefix: kind || null, limit: 500 }));
    } catch (e) {
      fail(e);
    }
  }, [text, status, kind, fail]);
  // Recarrega ao mudar filtros e quando tarefas terminam.
  const finishedCount = jobs.filter((j) => ["completed", "failed", "cancelled"].includes(j.status)).length;
  useEffect(() => {
    const id = window.setTimeout(load, 200);
    return () => window.clearTimeout(id);
  }, [load, finishedCount]);

  const clearAll = async () => {
    const { dialogs } = await import("../lib/api");
    if (!(await dialogs.confirm(t("hist.confirmClear")))) return;
    try {
      await api.clearHistory();
      await load();
    } catch (e) {
      fail(e);
    }
  };

  return (
    <div className="flex flex-col gap-4">
      <header className="flex flex-wrap items-center gap-3">
        <div className="rounded-xl bg-accent/15 p-2.5 text-accent">
          <History className="size-5" />
        </div>
        <div className="flex-1">
          <h1 className="text-xl font-semibold">{t("nav.history")}</h1>
          <p className="text-sm text-fg-muted">{t("hist.subtitle")}</p>
        </div>
        <Button variant="danger" disabled={!items.length} onClick={clearAll}>
          {t("hist.clear")}
        </Button>
      </header>
      <Card>
        <div className="grid gap-3 md:grid-cols-[2fr_1fr_1fr]">
          <TextInput type="search" label={<span className="inline-flex items-center gap-1"><Search className="size-3.5" />{t("hist.search")}</span>} value={text} onChange={setText} />
          <Select
            label={t("hist.status")}
            value={status}
            onChange={setStatus}
            options={[{ value: "", label: t("hist.all") }, ...["completed", "failed", "cancelled", "interrupted"].map((s) => ({ value: s, label: t(`status.${s}` as "status.completed") }))]}
          />
          <Select
            label={t("hist.type")}
            value={kind}
            onChange={setKind}
            options={[
              { value: "", label: t("hist.all") },
              { value: "video", label: t("nav.video") },
              { value: "audio", label: t("nav.audio") },
              { value: "image", label: t("nav.images") },
              { value: "pdf", label: "PDF" },
              { value: "office", label: t("nav.documents") },
              { value: "archive", label: t("nav.archives") },
              { value: "download", label: t("nav.downloads") },
              { value: "screen", label: t("nav.recorder") },
            ]}
          />
        </div>
      </Card>
      {items.length === 0 ? (
        <Card>
          <Empty icon={<History className="size-10" />} title={t("hist.empty")} />
        </Card>
      ) : (
        <ul className="flex flex-col gap-2">
          {items.map((j) => (
            <JobRow key={j.id} job={j} history />
          ))}
        </ul>
      )}
    </div>
  );
}
