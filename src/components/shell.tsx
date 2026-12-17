import { useState, type ReactNode } from "react";
import { LogoMark, Wordmark } from "./brand";
import {
  Archive,
  AudioLines,
  Bookmark,
  CheckCircle2,
  DiscAlbum,
  Download,
  FileSearch,
  FileText,
  FolderOpen,
  History,
  Home,
  ImageDown,
  Info,
  ListChecks,
  Settings2,
  Video,
  Clapperboard,
  X,
  AlertTriangle,
} from "lucide-react";
import { api } from "../lib/api";
import { useI18n, type TKey } from "../i18n";
import { useApp, type Page } from "../stores/app";
import { Button, Modal, Notice, Select } from "./ui";

const NAV: Array<{ page: Page; icon: ReactNode; group: number }> = [
  { page: "home", icon: <Home className="size-4" />, group: 0 },
  { page: "video", icon: <Clapperboard className="size-4" />, group: 1 },
  { page: "audio", icon: <AudioLines className="size-4" />, group: 1 },
  { page: "images", icon: <ImageDown className="size-4" />, group: 1 },
  { page: "documents", icon: <FileText className="size-4" />, group: 1 },
  { page: "archives", icon: <Archive className="size-4" />, group: 1 },
  { page: "discs", icon: <DiscAlbum className="size-4" />, group: 2 },
  { page: "recorder", icon: <Video className="size-4" />, group: 2 },
  { page: "downloads", icon: <Download className="size-4" />, group: 2 },
  { page: "inspector", icon: <FileSearch className="size-4" />, group: 2 },
  { page: "queue", icon: <ListChecks className="size-4" />, group: 3 },
  { page: "history", icon: <History className="size-4" />, group: 3 },
  { page: "presets", icon: <Bookmark className="size-4" />, group: 3 },
  { page: "settings", icon: <Settings2 className="size-4" />, group: 3 },
];

export function Logo({ className = "size-9" }: { className?: string }) {
  return <LogoMark className={className} />;
}

export function Sidebar() {
  const { t } = useI18n();
  const { page, go, summary } = useApp();
  const busy = (summary?.running ?? 0) + (summary?.pending ?? 0);
  return (
    <nav aria-label={t("nav.main")} className="flex w-56 shrink-0 flex-col gap-1 border-r border-line bg-surface px-3 py-4">
      <div className="mb-4 flex items-center gap-2 px-2">
        <Logo />
        <div>
          <p className="leading-tight">
            <Wordmark />
          </p>
          <p className="text-[11px] leading-tight text-fg-subtle">{t("app.slogan")}</p>
        </div>
      </div>
      {NAV.map((n, i) => (
        <div key={n.page}>
          {i > 0 && NAV[i - 1]!.group !== n.group && <hr className="my-2 border-line" />}
          <button
            type="button"
            onClick={() => go(n.page)}
            aria-current={page === n.page ? "page" : undefined}
            className={`flex w-full items-center gap-3 rounded-lg px-3 py-2 text-sm transition-colors ${page === n.page ? "bg-accent/15 font-medium text-accent" : "text-fg-muted hover:bg-surface-2 hover:text-fg"}`}
          >
            {n.icon}
            <span className="flex-1 text-left">{t(`nav.${n.page}` as TKey)}</span>
            {n.page === "queue" && busy > 0 && <span className="rounded-full bg-accent px-1.5 text-xs font-semibold text-ink">{busy}</span>}
          </button>
        </div>
      ))}
      <p className="mt-auto px-2 pt-4 text-[11px] text-fg-subtle">GestDev</p>
    </nav>
  );
}

export function Toasts() {
  const { toasts, dismiss } = useApp();
  const { t } = useI18n();
  return (
    <div className="pointer-events-none fixed bottom-4 right-4 z-50 flex w-96 max-w-[calc(100vw-2rem)] flex-col gap-2" aria-live="polite" role="region" aria-label={t("common.notifications")}>
      {toasts.map((x) => (
        <div key={x.id} className={`pointer-events-auto flex items-start gap-3 rounded-lg border bg-surface px-4 py-3 shadow-xl ${x.kind === "error" ? "border-danger/50" : x.kind === "success" ? "border-success/50" : "border-line"}`} role={x.kind === "error" ? "alert" : "status"}>
          {x.kind === "error" ? <AlertTriangle className="mt-0.5 size-4 shrink-0 text-danger" aria-hidden /> : x.kind === "success" ? <CheckCircle2 className="mt-0.5 size-4 shrink-0 text-success" aria-hidden /> : <Info className="mt-0.5 size-4 shrink-0 text-accent" aria-hidden />}
          <div className="min-w-0 flex-1">
            <p className="text-sm text-fg">{x.title}</p>
            {x.detail && <p className="mt-0.5 break-words text-xs text-fg-subtle">{x.detail}</p>}
            {x.action && (
              <button
                type="button"
                className="mt-1 text-xs font-medium text-accent underline"
                onClick={() => {
                  x.action!.run();
                  dismiss(x.id);
                }}
              >
                {x.action.label}
              </button>
            )}
          </div>
          <button type="button" aria-label={t("common.close")} onClick={() => dismiss(x.id)} className="text-fg-subtle hover:text-fg">
            <X className="size-4" />
          </button>
        </div>
      ))}
    </div>
  );
}

export function CloseDialog() {
  const { t } = useI18n();
  const { closeRequested, setCloseRequested, summary, fail } = useApp();
  const [busy, setBusy] = useState(false);
  const quit = async (cancel: boolean) => {
    setBusy(true);
    try {
      await api.quitApp(cancel);
    } catch (e) {
      fail(e);
      setBusy(false);
    }
  };
  return (
    <Modal
      title={t("close.title")}
      open={closeRequested}
      onClose={() => setCloseRequested(false)}
      footer={
        <>
          <Button variant="ghost" onClick={() => setCloseRequested(false)}>
            {t("close.keep")}
          </Button>
          <Button variant="danger" busy={busy} onClick={() => quit(true)}>
            {t("close.cancelAndQuit")}
          </Button>
        </>
      }
    >
      <p className="text-sm text-fg-muted">{t("close.body", { running: summary?.running ?? 0, pending: summary?.pending ?? 0 })}</p>
      <p className="mt-2 text-xs text-fg-subtle">{t("close.recovery")}</p>
    </Modal>
  );
}

export function FirstRunWizard() {
  const { t } = useI18n();
  const { settings, saveSettings, caps } = useApp();
  const [step, setStep] = useState(0);
  const [lang, setLang] = useState(settings.language);
  const [theme, setTheme] = useState(settings.theme);
  const open = !settings.first_run_done;
  const missing = caps?.tools.filter((x) => !x.available) ?? [];
  const finish = () => saveSettings({ first_run_done: true, language: lang, theme });
  const steps = [
    <div key="0" className="flex flex-col gap-3">
      <div className="flex items-center gap-3">
        <Logo className="size-14" />
        <div>
          <p className="text-lg font-semibold">{t("wiz.welcome")}</p>
          <p className="text-sm text-fg-muted">{t("app.slogan")}</p>
        </div>
      </div>
      <p className="text-sm text-fg-muted">{t("wiz.intro")}</p>
      <Select label={t("set.language")} value={lang} onChange={(v) => { setLang(v); void saveSettings({ language: v }); }} options={[{ value: "pt-BR", label: "Português (Brasil)" }, { value: "en", label: "English" }]} />
      <Select label={t("set.theme")} value={theme} onChange={(v) => { setTheme(v); void saveSettings({ theme: v }); }} options={[{ value: "dark", label: t("set.dark") }, { value: "light", label: t("set.light") }, { value: "system", label: t("set.system") }]} />
    </div>,
    <div key="1" className="flex flex-col gap-3">
      <p className="font-medium">{t("wiz.engines")}</p>
      {!caps?.ready ? (
        <p className="text-sm text-fg-muted">{t("set.detecting")}</p>
      ) : missing.length === 0 ? (
        <Notice tone="success">{t("wiz.allEngines")}</Notice>
      ) : (
        <>
          <Notice tone={caps.essential_ok ? "warning" : "danger"}>{caps.essential_ok ? t("wiz.someMissing", { n: missing.length }) : t("home.missing")}</Notice>
          <code className="selectable block rounded bg-ink p-2 font-mono text-xs text-fg-muted">sudo apt install {[...new Set(missing.map((m) => m.package))].join(" ")}</code>
          <p className="text-xs text-fg-subtle">{t("wiz.noAutoInstall")}</p>
        </>
      )}
      {caps?.ready && <p className="text-sm text-fg-muted">{caps.hw.some((h) => h.verified.length) ? t("home.gpuOn", { gpu: caps.hw.filter((h) => h.verified.length).map((h) => h.label).join(", ") }) : t("wiz.cpu")}</p>}
    </div>,
    <div key="2" className="flex flex-col gap-3">
      <p className="font-medium">{t("wiz.output")}</p>
      <p className="flex items-center gap-2 text-sm text-fg-muted">
        <FolderOpen className="size-4" aria-hidden /> {settings.output_dir}
      </p>
      <p className="text-sm text-fg-muted">{t("wiz.privacy")}</p>
      <p className="text-sm text-fg-muted">{t("wiz.shortcuts")}</p>
    </div>,
  ];
  return (
    <Modal
      title={t("wiz.title", { step: step + 1, total: steps.length })}
      open={open}
      onClose={finish}
      footer={
        <>
          {step > 0 && (
            <Button variant="ghost" onClick={() => setStep(step - 1)}>
              {t("common.back")}
            </Button>
          )}
          {step < steps.length - 1 ? (
            <Button variant="primary" onClick={() => setStep(step + 1)}>
              {t("common.next")}
            </Button>
          ) : (
            <Button variant="primary" onClick={finish}>
              {t("wiz.start")}
            </Button>
          )}
        </>
      }
    >
      {steps[step]}
    </Modal>
  );
}
