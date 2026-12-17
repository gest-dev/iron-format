import { useState, type ReactNode } from "react";
import { FileDown, FileSearch, FolderOpen } from "lucide-react";
import { api, dialogs } from "../lib/api";
import { formatBytes, formatDuration } from "../lib/format";
import { useI18n } from "../i18n";
import { useApp } from "../stores/app";
import { useAddFiles, Thumb } from "../components/files";
import { Badge, Button, Card, Empty } from "../components/ui";
import type { FileEntry, MediaReport } from "../types/api";

/** Relatório textual legível (também usado na exportação). */
export function reportText(file: FileEntry, r: MediaReport): string {
  const L: string[] = [`IronFormat — ${file.name}`, `Tamanho: ${formatBytes(r.size)}`, `Categoria: ${r.category}`];
  if (r.media) {
    const m = r.media;
    L.push(`Contêiner: ${m.format_long || m.format_name}`, `Duração: ${formatDuration(m.duration)}`);
    if (m.bit_rate) L.push(`Taxa total: ${Math.round(m.bit_rate / 1000)} kbps`);
    if (m.chapters) L.push(`Capítulos: ${m.chapters}`);
    for (const s of m.streams) {
      const parts = [`#${s.index} ${s.kind}`, s.codec_long || s.codec];
      if (s.width) parts.push(`${s.width}×${s.height}`);
      if (s.fps) parts.push(`${s.fps.toFixed(2)} fps`);
      if (s.pix_fmt) parts.push(s.pix_fmt);
      if (s.sample_rate) parts.push(`${s.sample_rate} Hz`);
      if (s.channels) parts.push(`${s.channels} ch`);
      if (s.bit_rate) parts.push(`${Math.round(s.bit_rate / 1000)} kbps`);
      if (s.language) parts.push(s.language);
      if (s.bitmap_subtitle) parts.push("legenda em imagem");
      L.push("  " + parts.join(" · "));
    }
  }
  if (r.pdf) {
    L.push(`Páginas: ${r.pdf.pages}`, `Protegido: ${r.pdf.encrypted ? "sim" : "não"}`, `Assinado: ${r.pdf.signed ? "sim" : "não"}`);
    if (r.pdf.has_text !== null && r.pdf.has_text !== undefined) L.push(`Contém texto: ${r.pdf.has_text ? "sim" : "não (escaneado?)"}`);
    if (r.pdf.title) L.push(`Título: ${r.pdf.title}`);
    if (r.pdf.page_size) L.push(`Tamanho da página: ${r.pdf.page_size}`);
  }
  if (r.archive) {
    L.push(`Formato: ${r.archive.format}`, `Itens: ${r.archive.entries.length}`, `Tamanho descompactado: ${formatBytes(r.archive.total_size)}`);
    r.archive.warnings.forEach((w) => L.push(`Aviso: ${w}`));
  }
  if (r.exif) {
    for (const [k, v] of Object.entries(r.exif)) if (typeof v !== "object") L.push(`${k}: ${String(v)}`);
  }
  return L.join("\n") + "\n";
}

function Row({ k, v }: { k: string; v: ReactNode }) {
  return (
    <div className="grid grid-cols-[10rem_1fr] gap-2 py-1 text-sm">
      <dt className="text-fg-subtle">{k}</dt>
      <dd className="selectable break-words text-fg">{v}</dd>
    </div>
  );
}

export function InspectorPage() {
  const { t, locale } = useI18n();
  const { fail, toast } = useApp();
  const add = useAddFiles();
  const [file, setFile] = useState<FileEntry | null>(null);
  const [report, setReport] = useState<MediaReport | null>(null);
  const [busy, setBusy] = useState(false);

  const open = async (paths?: string[] | null) => {
    const picked = paths ?? (await dialogs.openFiles({ multiple: false }));
    const p: string[] | null = picked == null ? null : typeof picked === "string" ? [picked] : (picked as string[]);
    if (!p?.length) return;
    const [f] = await add(p.slice(0, 1), { recursive: false });
    if (!f) return;
    setFile(f);
    setReport(null);
    setBusy(true);
    try {
      setReport(await api.mediaInfo(f.path));
    } catch (e) {
      fail(e);
    } finally {
      setBusy(false);
    }
  };
  const exportReport = async (kind: "txt" | "json") => {
    if (!file || !report) return;
    const dest = await dialogs.saveFile(`${file.name}.${kind === "txt" ? "relatorio.txt" : "json"}`, [kind]);
    if (!dest) return;
    try {
      await api.saveReport(dest, kind === "txt" ? reportText(file, report) : JSON.stringify(report, null, 2));
      toast({ kind: "success", title: t("insp.saved") });
    } catch (e) {
      fail(e);
    }
  };

  const m = report?.media;
  return (
    <div className="flex flex-col gap-4">
      <header className="flex items-start gap-3">
        <div className="rounded-xl bg-accent/15 p-2.5 text-accent">
          <FileSearch className="size-5" />
        </div>
        <div className="flex-1">
          <h1 className="text-xl font-semibold">{t("nav.inspector")}</h1>
          <p className="text-sm text-fg-muted">{t("insp.subtitle")}</p>
        </div>
        <Button icon={<FolderOpen className="size-4" />} onClick={() => open()} busy={busy} data-open-files>
          {t("files.choose")}
        </Button>
      </header>

      {!file ? (
        <Card>
          <Empty icon={<FileSearch className="size-10" />} title={t("insp.empty")}>
            <p className="text-sm">{t("insp.emptyHint")}</p>
          </Empty>
        </Card>
      ) : (
        <>
          <Card
            title={
              <span className="flex items-center gap-3">
                <Thumb file={file} size={56} />
                <span>
                  <span className="block">{file.name}</span>
                  <span className="block text-xs font-normal text-fg-subtle">{file.path}</span>
                </span>
              </span>
            }
            actions={
              report && (
                <>
                  <Button variant="ghost" icon={<FileDown className="size-4" />} onClick={() => exportReport("txt")}>
                    TXT
                  </Button>
                  <Button variant="ghost" icon={<FileDown className="size-4" />} onClick={() => exportReport("json")}>
                    JSON
                  </Button>
                </>
              )
            }
          >
            {report && (
              <dl>
                <Row k={t("insp.size")} v={formatBytes(report.size, locale)} />
                <Row k={t("insp.category")} v={report.category} />
                {m && (
                  <>
                    <Row k={t("insp.container")} v={m.format_long || m.format_name} />
                    <Row k={t("insp.duration")} v={formatDuration(m.duration)} />
                    {m.bit_rate ? <Row k={t("insp.bitrate")} v={`${Math.round(m.bit_rate / 1000)} kbps`} /> : null}
                    {m.chapters > 0 && <Row k={t("insp.chapters")} v={m.chapters} />}
                  </>
                )}
                {report.pdf && (
                  <>
                    <Row k={t("insp.pages")} v={report.pdf.pages} />
                    <Row k={t("insp.protected")} v={report.pdf.encrypted ? <Badge tone="warning">{t("common.yes")}</Badge> : t("common.no")} />
                    <Row k={t("insp.signed")} v={report.pdf.signed ? <Badge tone="accent">{t("common.yes")}</Badge> : t("common.no")} />
                    <Row k={t("insp.hasText")} v={report.pdf.has_text === false ? t("insp.scanned") : report.pdf.has_text ? t("common.yes") : "—"} />
                    {report.pdf.title && <Row k={t("tags.title")} v={report.pdf.title} />}
                    {report.pdf.author && <Row k={t("pdf.author")} v={report.pdf.author} />}
                    {report.pdf.producer && <Row k={t("insp.producer")} v={report.pdf.producer} />}
                    {report.pdf.page_size && <Row k={t("insp.pageSize")} v={report.pdf.page_size} />}
                    {report.pdf.pdf_version && <Row k={t("insp.version")} v={report.pdf.pdf_version} />}
                  </>
                )}
                {report.archive && (
                  <>
                    <Row k={t("audio.format")} v={report.archive.format} />
                    <Row k={t("arc.itemsLabel")} v={report.archive.entries.length} />
                    <Row k={t("insp.unpacked")} v={formatBytes(report.archive.total_size, locale)} />
                    {report.archive.warnings.map((w) => (
                      <Row key={w} k={t("insp.warning")} v={<span className="text-warning">{w}</span>} />
                    ))}
                  </>
                )}
              </dl>
            )}
          </Card>
          {m && m.streams.length > 0 && (
            <Card title={t("insp.streams")}>
              <div className="overflow-x-auto">
                <table className="w-full text-left text-sm">
                  <thead className="text-xs text-fg-subtle">
                    <tr>
                      <th className="py-1 pr-3">#</th>
                      <th className="pr-3">{t("insp.type")}</th>
                      <th className="pr-3">Codec</th>
                      <th className="pr-3">{t("insp.details")}</th>
                      <th className="pr-3">{t("insp.lang")}</th>
                    </tr>
                  </thead>
                  <tbody className="selectable">
                    {m.streams.map((s) => (
                      <tr key={s.index} className="border-t border-line">
                        <td className="py-1.5 pr-3 tabular-nums">{s.index}</td>
                        <td className="pr-3">{t(`stream.${s.kind}` as "stream.video")}</td>
                        <td className="pr-3">{s.codec_long || s.codec}</td>
                        <td className="pr-3 text-fg-muted">
                          {[s.width && `${s.width}×${s.height}`, s.fps && `${s.fps.toFixed(2)} fps`, s.pix_fmt, s.sample_rate && `${s.sample_rate} Hz`, s.channel_layout ?? (s.channels ? `${s.channels} ch` : null), s.bit_rate && `${Math.round(s.bit_rate / 1000)} kbps`, s.rotation ? `${s.rotation}°` : null, s.bitmap_subtitle && t("insp.bitmapSub"), s.attached_pic && t("insp.cover"), s.default && t("insp.default")]
                            .filter(Boolean)
                            .join(" · ")}
                        </td>
                        <td className="pr-3">{s.language ?? "—"}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </Card>
          )}
          {report?.exif && (
            <Card title={t("insp.exif")}>
              <dl className="max-h-96 overflow-y-auto">
                {Object.entries(report.exif)
                  .filter(([, v]) => typeof v !== "object")
                  .map(([k, v]) => (
                    <Row key={k} k={k} v={String(v)} />
                  ))}
              </dl>
            </Card>
          )}
        </>
      )}
    </div>
  );
}
