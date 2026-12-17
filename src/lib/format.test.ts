import { baseName, dirName, extOf, formatBytes, formatDuration, formatEta, formatTime, parseTime, shortPath, validateRanges } from "./format";

describe("formatBytes", () => {
  it("formata unidades binárias", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(1536)).toBe("1,5 KB");
    expect(formatBytes(50 * 1024 * 1024)).toBe("50 MB");
    expect(formatBytes(1536, "en")).toBe("1.5 KB");
  });
  it("valores inválidos viram travessão", () => {
    expect(formatBytes(null)).toBe("—");
    expect(formatBytes(-1)).toBe("—");
    expect(formatBytes(Number.NaN)).toBe("—");
  });
});

describe("tempo", () => {
  it("formatDuration", () => {
    expect(formatDuration(65)).toBe("1:05");
    expect(formatDuration(3725.4)).toBe("1:02:05");
    expect(formatDuration(undefined)).toBe("—");
  });
  it("parseTime aceita formatos comuns", () => {
    expect(parseTime("90")).toBe(90);
    expect(parseTime("1:30")).toBe(90);
    expect(parseTime("01:02:03")).toBe(3723);
    expect(parseTime("1,5")).toBe(1.5);
    expect(parseTime("1:30.5")).toBe(90.5);
  });
  it("parseTime rejeita entradas inválidas", () => {
    for (const bad of ["", "abc", "1:60", "-5", "1:2:3:4", "1:30; rm -rf"]) expect(parseTime(bad)).toBeNull();
  });
  it("formatTime é inverso aproximado de parseTime", () => {
    expect(formatTime(3723)).toBe("01:02:03");
    expect(parseTime(formatTime(90.5))).toBeCloseTo(90.5);
  });
  it("formatEta", () => {
    expect(formatEta(null)).toBe("");
    expect(formatEta(12.2)).toBe("13 s");
    expect(formatEta(125)).toBe("2:05");
  });
});

describe("caminhos", () => {
  it("partes do caminho com acentos e espaços", () => {
    const p = "/home/ana/Vídeos/Férias 2026/clip final.MP4";
    expect(baseName(p)).toBe("clip final.MP4");
    expect(dirName(p)).toBe("/home/ana/Vídeos/Férias 2026");
    expect(extOf(p)).toBe("mp4");
    expect(extOf("/tmp/.oculto")).toBe("");
  });
  it("shortPath oculta o nome do usuário", () => {
    expect(shortPath("/home/ana/x.mp4")).toBe("~/x.mp4");
    expect(shortPath("/srv/x.mp4")).toBe("/srv/x.mp4");
  });
});

describe("validateRanges", () => {
  it("aceita faixas válidas", () => {
    expect(validateRanges("1-3,5,7-z", 10)).toBeNull();
    expect(validateRanges("2-fim")).toBeNull();
  });
  it("aponta o trecho inválido", () => {
    expect(validateRanges("1-3,0", 10)).toBe("0");
    expect(validateRanges("1-2-3")).toBe("1-2-3");
    expect(validateRanges("4-20", 10)).toBe("4-20");
    expect(validateRanges("a")).toBe("a");
  });
});
