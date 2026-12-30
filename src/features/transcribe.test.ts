import type { FormCtx } from "../components/operation";
import { AUDIO_ACTIONS } from "./audio";
import { transcribe } from "./transcribe";
import { VIDEO_ACTIONS } from "./video";

const ctx = { t: (k: string) => k } as unknown as FormCtx;

describe("Transcrever para texto", () => {
  it("aparece em Vídeo e em Áudio", () => {
    for (const l of [VIDEO_ACTIONS, AUDIO_ACTIONS]) expect(l.some((a) => a.id === "transcribe")).toBe(true);
  });
  it("gera a operação e recupera as opções de um preset", () => {
    const spec = transcribe.build({ ...transcribe.defaults, vtt: true, srt: false }, ctx);
    expect(spec).toEqual({ kind: "transcribe", model: "small", language: "pt", formats: ["txt", "vtt"] });
    if ("error" in spec) throw new Error("spec inválida");
    expect(transcribe.fromSpec!(spec, transcribe.defaults)).toMatchObject({ txt: true, srt: false, vtt: true });
  });
  it("exige ao menos um formato", () => {
    expect(transcribe.build({ ...transcribe.defaults, txt: false, srt: false }, ctx)).toEqual({ error: "transcribe.err" });
  });
});
