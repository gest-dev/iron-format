import type { FileEntry } from "../types/api";
import { officeTargets, pdfConvertSpec } from "./documents";

const file = (name: string): FileEntry => {
  const ext = name.split(".").pop()!.toLowerCase();
  return { path: `/tmp/${name}`, name, ext, size: 1, category: ext === "pdf" ? "pdf" : "document", audio_tracks: 0, subtitle_tracks: 0 };
};

describe("Converter documento aceita PDF", () => {
  it("PDF oferece formatos editáveis, texto, HTML e imagens", () => {
    expect(officeTargets([file("Guia-API.pdf")])).toEqual(["docx", "odt", "xlsx", "ods", "csv", "txt", "html", "png", "jpg"]);
  });
  it("documentos de escritório continuam com seus destinos", () => {
    expect(officeTargets([file("a.docx")])).toContain("pdf");
    expect(officeTargets([file("a.docx")])).not.toContain("docx");
  });
  it("encaminha cada destino de PDF ao motor correto", () => {
    expect(pdfConvertSpec("docx")).toEqual({ kind: "pdf_to_office", format: "docx" });
    expect(pdfConvertSpec("xlsx")).toEqual({ kind: "pdf_to_office", format: "xlsx" });
    expect(pdfConvertSpec("csv")).toEqual({ kind: "pdf_to_office", format: "csv" });
    expect(pdfConvertSpec("txt")).toEqual({ kind: "pdf_to_text" });
    expect(pdfConvertSpec("html")).toEqual({ kind: "pdf_to_html" });
    expect(pdfConvertSpec("png")).toEqual({ kind: "pdf_to_images", format: "png", dpi: 150, ranges: "" });
  });
});
