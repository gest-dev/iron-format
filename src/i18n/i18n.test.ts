import { en } from "./en";
import { interpolate, resolveLang, translate } from "./index";
import { ptBR } from "./pt-BR";

describe("i18n", () => {
  it("pt-BR e en têm exatamente as mesmas chaves", () => {
    const a = Object.keys(ptBR).sort();
    const b = Object.keys(en).sort();
    expect(b.filter((k) => !a.includes(k))).toEqual([]);
    expect(a.filter((k) => !b.includes(k))).toEqual([]);
  });
  it("nenhum texto vazio", () => {
    for (const [k, v] of Object.entries(ptBR)) expect(v.trim(), k).not.toBe("");
    for (const [k, v] of Object.entries(en)) expect(v.trim(), k).not.toBe("");
  });
  it("mesmos marcadores {var} nos dois idiomas", () => {
    const vars = (s: string) => (s.match(/\{\w+\}/g) ?? []).sort().join(",");
    for (const k of Object.keys(ptBR) as (keyof typeof ptBR)[]) expect(vars(en[k]), k).toBe(vars(ptBR[k]));
  });
  it("interpolação e resolução de idioma", () => {
    expect(interpolate("{n} arquivos", { n: 3 })).toBe("3 arquivos");
    expect(interpolate("{x} fica", {})).toBe("{x} fica");
    expect(resolveLang("en-US")).toBe("en");
    expect(resolveLang("pt-BR")).toBe("pt-BR");
    expect(translate("en", "app.slogan")).toBe("Convert without limits.");
  });
});
