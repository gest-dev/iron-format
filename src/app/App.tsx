import { useEffect, useState, type ReactNode } from "react";
import { api, isTauri, onFileDrop } from "../lib/api";
import { I18nProvider, resolveLang, useI18n } from "../i18n";
import { AppProvider, useApp, type Page } from "../stores/app";
import { CloseDialog, FirstRunWizard, Sidebar, Toasts } from "../components/shell";
import { HomePage, useRouteFiles } from "../features/home";
import { VideoPage } from "../features/video";
import { AudioPage } from "../features/audio";
import { ImagesPage } from "../features/images";
import { DocumentsPage } from "../features/documents";
import { ArchivesPage } from "../features/archives";
import { DiscsPage } from "../features/discs";
import { RecorderPage } from "../features/recorder";
import { DownloadsPage } from "../features/downloads";
import { InspectorPage } from "../features/inspector";
import { HistoryPage, QueuePage } from "../features/queue";
import { PresetsPage, SettingsPage } from "../features/settings";

/** Aplica tema, escala de fonte e redução de movimento ao documento. */
function useAppearance() {
  const { settings } = useApp();
  useEffect(() => {
    const root = document.documentElement;
    const mq = window.matchMedia?.("(prefers-color-scheme: light)");
    const apply = () => {
      const theme = settings.theme === "system" ? (mq?.matches ? "light" : "dark") : settings.theme;
      root.dataset.theme = theme;
    };
    apply();
    root.dataset.reduceMotion = String(settings.reduce_motion);
    root.style.setProperty("--font-scale", String(settings.font_scale || 1));
    root.lang = resolveLang(settings.language);
    mq?.addEventListener?.("change", apply);
    return () => mq?.removeEventListener?.("change", apply);
  }, [settings.theme, settings.reduce_motion, settings.font_scale, settings.language]);
}

/** Atalhos: Ctrl+O abrir, Ctrl+Enter enfileirar, Ctrl+, configurações, Ctrl+1..9 navegação. */
function useShortcuts() {
  const { go } = useApp();
  useEffect(() => {
    const pages: Page[] = ["home", "video", "audio", "images", "documents", "archives", "queue", "history", "settings"];
    const onKey = (e: KeyboardEvent) => {
      if (!e.ctrlKey || e.altKey) return;
      if (e.key === ",") {
        e.preventDefault();
        go("settings");
      } else if (e.key === "Enter") {
        const btn = document.querySelector<HTMLButtonElement>("[data-primary-action]:not(:disabled)");
        if (btn) {
          e.preventDefault();
          btn.click();
        }
      } else if (e.key.toLowerCase() === "o") {
        e.preventDefault();
        document.querySelector<HTMLButtonElement>("main [data-open-files]")?.click();
      } else if (/^[1-9]$/.test(e.key)) {
        e.preventDefault();
        go(pages[Number(e.key) - 1]!);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [go]);
}

function Shell() {
  const { page, go, loaded } = useApp();
  const { t } = useI18n();
  const route = useRouteFiles();
  const [dragging, setDragging] = useState(false);
  useAppearance();
  useShortcuts();

  // Arrastar e soltar em qualquer tela.
  useEffect(() => {
    const un = onFileDrop(
      async (paths) => {
        const groups = await route(paths);
        if (groups) go("home");
      },
      setDragging,
    );
    return () => {
      un.then((f) => f()).catch(() => {});
    };
  }, [route, go]);

  // Arquivos recebidos na abertura ("Abrir com IronFormat").
  useEffect(() => {
    if (!loaded || !isTauri()) return;
    api
      .getLaunchFiles()
      .then((files) => {
        if (files.length) void route(files, "home");
      })
      .catch(() => {});
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [loaded]);

  const pages: Record<Page, ReactNode> = {
    home: <HomePage dragging={dragging} />,
    video: <VideoPage />,
    audio: <AudioPage />,
    images: <ImagesPage />,
    documents: <DocumentsPage />,
    archives: <ArchivesPage />,
    discs: <DiscsPage />,
    recorder: <RecorderPage />,
    downloads: <DownloadsPage />,
    inspector: <InspectorPage />,
    queue: <QueuePage />,
    history: <HistoryPage />,
    presets: <PresetsPage />,
    settings: <SettingsPage />,
  };

  return (
    <div className="flex h-full">
      <a href="#main" className="sr-only-focusable fixed left-2 top-2 z-50 rounded bg-accent px-3 py-2 text-ink">
        {t("common.skip")}
      </a>
      <Sidebar />
      <main id="main" className="relative min-w-0 flex-1 overflow-y-auto px-6 py-5" tabIndex={-1}>
        {dragging && page !== "home" && (
          <div className="pointer-events-none fixed inset-0 z-40 flex items-center justify-center border-4 border-dashed border-accent bg-accent/10">
            <p className="rounded-lg bg-surface px-4 py-2 text-lg font-medium text-fg">{t("home.dropHere")}</p>
          </div>
        )}
        <div className="mx-auto max-w-7xl">{pages[page]}</div>
      </main>
      <Toasts />
      <CloseDialog />
      <FirstRunWizard />
    </div>
  );
}

function WithI18n() {
  const { settings } = useApp();
  return (
    <I18nProvider lang={resolveLang(settings.language)}>
      <Shell />
    </I18nProvider>
  );
}

export default function App() {
  return (
    <AppProvider>
      <WithI18n />
    </AppProvider>
  );
}
