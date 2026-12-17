import { describe, expect, it } from "vitest";
import { ytdlpAgeDays } from "./downloads";

describe("ytdlpAgeDays", () => {
  const now = new Date(Date.UTC(2026, 11, 17));
  it("calcula a idade da versão do yt-dlp", () => {
    expect(ytdlpAgeDays("2026.03.17", now)).toBe(275);
    expect(ytdlpAgeDays("2026.12.12", now)).toBe(5);
    expect(ytdlpAgeDays("yt-dlp 2025.11.12.232229", now)).toBeGreaterThan(30);
  });
  it("retorna null sem versão reconhecível", () => {
    expect(ytdlpAgeDays(null, now)).toBeNull();
    expect(ytdlpAgeDays("nightly", now)).toBeNull();
  });
});
