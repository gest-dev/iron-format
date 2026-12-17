import { createContext, useCallback, useContext, useMemo, type ReactNode } from "react";
import { ptBR, type Dict, type TKey } from "./pt-BR";
import { en } from "./en";

export type Lang = "pt-BR" | "en";
export type { TKey };

const DICTS: Record<Lang, Dict> = { "pt-BR": ptBR, en };

export function resolveLang(v: string | undefined | null): Lang {
  if (v === "en" || v?.startsWith("en")) return "en";
  if (v === "system" || !v) {
    const nav = typeof navigator !== "undefined" ? navigator.language : "pt-BR";
    return nav.toLowerCase().startsWith("en") ? "en" : "pt-BR";
  }
  return "pt-BR";
}

/** Substitui {nome} pelos valores informados. */
export function interpolate(s: string, vars?: Record<string, string | number>): string {
  if (!vars) return s;
  return s.replace(/\{(\w+)\}/g, (m, k: string) => (k in vars ? String(vars[k]) : m));
}

export function translate(lang: Lang, key: TKey, vars?: Record<string, string | number>): string {
  const d = DICTS[lang] ?? ptBR;
  return interpolate(d[key] ?? ptBR[key] ?? key, vars);
}

interface I18nCtx {
  lang: Lang;
  t: (key: TKey, vars?: Record<string, string | number>) => string;
  locale: string;
}

const Ctx = createContext<I18nCtx>({
  lang: "pt-BR",
  t: (k, v) => translate("pt-BR", k, v),
  locale: "pt-BR",
});

export function I18nProvider({ lang, children }: { lang: Lang; children: ReactNode }) {
  const t = useCallback((key: TKey, vars?: Record<string, string | number>) => translate(lang, key, vars), [lang]);
  const value = useMemo(() => ({ lang, t, locale: lang === "en" ? "en-US" : "pt-BR" }), [lang, t]);
  return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
}

export function useI18n() {
  return useContext(Ctx);
}
