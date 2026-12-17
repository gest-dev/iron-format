// Componentes básicos acessíveis (rótulos ligados, foco visível, estados claros).
import { useEffect, useId, useRef, type ButtonHTMLAttributes, type ReactNode } from "react";
import { Loader2, X } from "lucide-react";
import { parseTime, formatTime } from "../lib/format";

type BtnVariant = "primary" | "secondary" | "ghost" | "danger";

export function Button({
  variant = "secondary",
  icon,
  busy,
  children,
  className = "",
  ...rest
}: ButtonHTMLAttributes<HTMLButtonElement> & { variant?: BtnVariant; icon?: ReactNode; busy?: boolean }) {
  const styles: Record<BtnVariant, string> = {
    primary: "bg-accent text-ink hover:bg-accent-strong font-semibold",
    secondary: "bg-surface-2 text-fg hover:bg-surface-3 border border-line",
    ghost: "text-fg-muted hover:text-fg hover:bg-surface-2",
    danger: "bg-danger/15 text-danger hover:bg-danger/25 border border-danger/40",
  };
  return (
    <button
      type="button"
      className={`inline-flex items-center justify-center gap-2 rounded-lg px-3 py-2 text-sm transition-colors disabled:cursor-not-allowed disabled:opacity-50 ${styles[variant]} ${className}`}
      disabled={rest.disabled || busy}
      aria-busy={busy || undefined}
      {...rest}
    >
      {busy ? <Loader2 className="size-4 animate-spin" aria-hidden /> : icon}
      {children}
    </button>
  );
}

export function IconButton({ label, icon, ...rest }: ButtonHTMLAttributes<HTMLButtonElement> & { label: string; icon: ReactNode }) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      className="inline-flex size-8 items-center justify-center rounded-md text-fg-muted hover:bg-surface-2 hover:text-fg disabled:opacity-40"
      {...rest}
    >
      {icon}
    </button>
  );
}

export function Card({ title, actions, children, className = "" }: { title?: ReactNode; actions?: ReactNode; children: ReactNode; className?: string }) {
  return (
    <section className={`rounded-xl border border-line bg-surface p-4 ${className}`}>
      {(title || actions) && (
        <header className="mb-3 flex items-center justify-between gap-2">
          {title && <h2 className="text-sm font-semibold text-fg">{title}</h2>}
          {actions && <div className="flex items-center gap-2">{actions}</div>}
        </header>
      )}
      {children}
    </section>
  );
}

export function Field({ label, hint, error, children, id }: { label: ReactNode; hint?: ReactNode; error?: ReactNode; children: (id: string) => ReactNode; id?: string }) {
  const auto = useId();
  const fid = id ?? auto;
  return (
    <div className="flex flex-col gap-1">
      <label htmlFor={fid} className="text-xs font-medium text-fg-muted">
        {label}
      </label>
      {children(fid)}
      {error ? (
        <p role="alert" className="text-xs text-danger">
          {error}
        </p>
      ) : (
        hint && <p className="text-xs text-fg-subtle">{hint}</p>
      )}
    </div>
  );
}

const inputCls =
  "w-full rounded-lg border border-line bg-surface-2 px-3 py-2 text-sm text-fg placeholder:text-fg-subtle focus:border-accent disabled:opacity-50";

export function TextInput({ label, value, onChange, hint, error, placeholder, type = "text", disabled, autoComplete }: {
  label: ReactNode;
  value: string;
  onChange: (v: string) => void;
  hint?: ReactNode;
  error?: ReactNode;
  placeholder?: string;
  type?: "text" | "password" | "url" | "search";
  disabled?: boolean;
  autoComplete?: string;
}) {
  return (
    <Field label={label} hint={hint} error={error}>
      {(id) => (
        <input
          id={id}
          type={type}
          className={inputCls}
          value={value}
          placeholder={placeholder}
          disabled={disabled}
          autoComplete={autoComplete ?? (type === "password" ? "new-password" : "off")}
          spellCheck={false}
          aria-invalid={error ? true : undefined}
          onChange={(e) => onChange(e.target.value)}
        />
      )}
    </Field>
  );
}

export function NumberInput({ label, value, onChange, min, max, step, hint, suffix, placeholder, disabled }: {
  label: ReactNode;
  value: number | null | undefined;
  onChange: (v: number | null) => void;
  min?: number;
  max?: number;
  step?: number;
  hint?: ReactNode;
  suffix?: string;
  placeholder?: string;
  disabled?: boolean;
}) {
  const out = value !== null && value !== undefined && ((min !== undefined && value < min) || (max !== undefined && value > max));
  return (
    <Field label={label} hint={hint} error={out ? `${min ?? "…"} – ${max ?? "…"}` : undefined}>
      {(id) => (
        <div className="flex items-center gap-2">
          <input
            id={id}
            type="number"
            className={inputCls}
            value={value ?? ""}
            min={min}
            max={max}
            step={step}
            placeholder={placeholder}
            disabled={disabled}
            aria-invalid={out || undefined}
            onChange={(e) => {
              const v = e.target.value;
              onChange(v === "" ? null : Number(v));
            }}
          />
          {suffix && <span className="shrink-0 text-xs text-fg-subtle">{suffix}</span>}
        </div>
      )}
    </Field>
  );
}

/** Campo de tempo "hh:mm:ss" com validação; armazena segundos. */
export function TimeInput({ label, value, onChange, hint, max, optional }: {
  label: ReactNode;
  value: number | null;
  onChange: (v: number | null) => void;
  hint?: ReactNode;
  max?: number;
  optional?: boolean;
}) {
  const ref = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (ref.current && document.activeElement !== ref.current) ref.current.value = value === null ? "" : formatTime(value);
  }, [value]);
  return (
    <Field label={label} hint={hint}>
      {(id) => (
        <input
          id={id}
          ref={ref}
          className={inputCls}
          defaultValue={value === null ? "" : formatTime(value)}
          placeholder={optional ? "—" : "00:00:00"}
          inputMode="decimal"
          onBlur={(e) => {
            const raw = e.target.value;
            if (!raw.trim()) {
              onChange(null);
              return;
            }
            const v = parseTime(raw);
            if (v === null || (max !== undefined && v > max)) {
              e.target.setAttribute("aria-invalid", "true");
              e.target.value = value === null ? "" : formatTime(value);
              return;
            }
            e.target.removeAttribute("aria-invalid");
            onChange(v);
            e.target.value = formatTime(v);
          }}
        />
      )}
    </Field>
  );
}

export function Select<T extends string>({ label, value, onChange, options, hint, disabled }: {
  label: ReactNode;
  value: T;
  onChange: (v: T) => void;
  options: Array<{ value: T; label: string; disabled?: boolean; title?: string }>;
  hint?: ReactNode;
  disabled?: boolean;
}) {
  return (
    <Field label={label} hint={hint}>
      {(id) => (
        <select id={id} className={inputCls} value={value} disabled={disabled} onChange={(e) => onChange(e.target.value as T)}>
          {options.map((o) => (
            <option key={o.value} value={o.value} disabled={o.disabled} title={o.title}>
              {o.label}
            </option>
          ))}
        </select>
      )}
    </Field>
  );
}

export function Toggle({ label, checked, onChange, hint, disabled }: { label: ReactNode; checked: boolean; onChange: (v: boolean) => void; hint?: ReactNode; disabled?: boolean }) {
  const id = useId();
  return (
    <div className="flex items-start gap-3">
      <button
        id={id}
        type="button"
        role="switch"
        aria-checked={checked}
        disabled={disabled}
        onClick={() => onChange(!checked)}
        className={`mt-0.5 inline-flex h-5 w-9 shrink-0 items-center rounded-full border transition-colors disabled:opacity-50 ${checked ? "border-accent bg-accent" : "border-line bg-surface-3"}`}
      >
        <span className={`size-3.5 rounded-full bg-white shadow transition-transform ${checked ? "translate-x-4.5" : "translate-x-0.5"}`} />
      </button>
      <label htmlFor={id} className="flex cursor-pointer flex-col">
        <span className="text-sm text-fg">{label}</span>
        {hint && <span className="text-xs text-fg-subtle">{hint}</span>}
      </label>
    </div>
  );
}

export function Slider({ label, value, onChange, min, max, step = 1, format }: {
  label: ReactNode;
  value: number;
  onChange: (v: number) => void;
  min: number;
  max: number;
  step?: number;
  format?: (v: number) => string;
}) {
  return (
    <Field label={<span className="flex justify-between"><span>{label}</span><span className="tabular-nums text-fg">{format ? format(value) : value}</span></span>}>
      {(id) => (
        <input id={id} type="range" className="w-full accent-[var(--color-accent)]" min={min} max={max} step={step} value={value} onChange={(e) => onChange(Number(e.target.value))} />
      )}
    </Field>
  );
}

export function Segmented<T extends string>({ value, onChange, options, label }: { value: T; onChange: (v: T) => void; options: Array<{ value: T; label: string; icon?: ReactNode }>; label: string }) {
  return (
    <div role="radiogroup" aria-label={label} className="inline-flex flex-wrap gap-1 rounded-lg border border-line bg-surface-2 p-1">
      {options.map((o) => (
        <button
          key={o.value}
          type="button"
          role="radio"
          aria-checked={value === o.value}
          onClick={() => onChange(o.value)}
          className={`inline-flex items-center gap-1.5 rounded-md px-3 py-1.5 text-sm ${value === o.value ? "bg-accent text-ink font-medium" : "text-fg-muted hover:text-fg"}`}
        >
          {o.icon}
          {o.label}
        </button>
      ))}
    </div>
  );
}

export function Badge({ children, tone = "neutral" }: { children: ReactNode; tone?: "neutral" | "accent" | "success" | "warning" | "danger" }) {
  const tones = {
    neutral: "bg-surface-3 text-fg-muted",
    accent: "bg-accent/15 text-accent",
    success: "bg-success/15 text-success",
    warning: "bg-warning/15 text-warning",
    danger: "bg-danger/15 text-danger",
  };
  return <span className={`inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-xs font-medium ${tones[tone]}`}>{children}</span>;
}

export function Progress({ value, label, indeterminate }: { value: number | null | undefined; label: string; indeterminate?: boolean }) {
  const pct = value === null || value === undefined ? null : Math.max(0, Math.min(100, value * 100));
  return (
    <div
      role="progressbar"
      aria-label={label}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={pct === null ? undefined : Math.round(pct)}
      className="h-1.5 w-full overflow-hidden rounded-full bg-surface-3"
    >
      <div
        className={`h-full rounded-full bg-accent transition-[width] duration-300 ${pct === null || indeterminate ? "animate-pulse w-1/3" : ""}`}
        style={pct === null ? undefined : { width: `${pct}%` }}
      />
    </div>
  );
}

export function Modal({ title, open, onClose, children, footer, wide }: { title: string; open: boolean; onClose: () => void; children: ReactNode; footer?: ReactNode; wide?: boolean }) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const prev = document.activeElement as HTMLElement | null;
    const el = ref.current;
    el?.querySelector<HTMLElement>("input,select,textarea,button:not([data-close])")?.focus();
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        onClose();
      }
      if (e.key === "Tab" && el) {
        const f = Array.from(el.querySelectorAll<HTMLElement>("button,input,select,textarea,a[href],[tabindex]:not([tabindex='-1'])")).filter((x) => !x.hasAttribute("disabled"));
        if (!f.length) return;
        const first = f[0]!;
        const last = f[f.length - 1]!;
        if (e.shiftKey && document.activeElement === first) {
          e.preventDefault();
          last.focus();
        } else if (!e.shiftKey && document.activeElement === last) {
          e.preventDefault();
          first.focus();
        }
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => {
      window.removeEventListener("keydown", onKey, true);
      prev?.focus?.();
    };
  }, [open, onClose]);
  if (!open) return null;
  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div ref={ref} role="dialog" aria-modal="true" aria-label={title} className={`flex max-h-[90vh] w-full flex-col rounded-xl border border-line bg-surface shadow-2xl ${wide ? "max-w-4xl" : "max-w-lg"}`}>
        <header className="flex items-center justify-between border-b border-line px-5 py-3">
          <h2 className="font-semibold text-fg">{title}</h2>
          <IconButton label="Fechar" data-close icon={<X className="size-4" />} onClick={onClose} />
        </header>
        <div className="overflow-y-auto px-5 py-4">{children}</div>
        {footer && <footer className="flex justify-end gap-2 border-t border-line px-5 py-3">{footer}</footer>}
      </div>
    </div>
  );
}

export function Empty({ icon, title, children }: { icon: ReactNode; title: string; children?: ReactNode }) {
  return (
    <div className="flex flex-col items-center justify-center gap-2 py-10 text-center text-fg-muted">
      <div className="text-fg-subtle">{icon}</div>
      <p className="font-medium text-fg">{title}</p>
      {children}
    </div>
  );
}

export function Notice({ tone = "info", children, title }: { tone?: "info" | "warning" | "danger" | "success"; children?: ReactNode; title?: ReactNode }) {
  const tones = {
    info: "border-accent/40 bg-accent/10",
    warning: "border-warning/40 bg-warning/10",
    danger: "border-danger/40 bg-danger/10",
    success: "border-success/40 bg-success/10",
  };
  return (
    <div role={tone === "danger" ? "alert" : "status"} className={`rounded-lg border px-3 py-2 text-sm text-fg ${tones[tone]}`}>
      {title && <p className="font-medium">{title}</p>}
      {children && <div className="text-fg-muted">{children}</div>}
    </div>
  );
}
