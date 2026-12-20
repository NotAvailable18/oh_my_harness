import { ReactNode, useEffect } from "react";

/** Нижняя шторка (bottom sheet) — основной модал мобильного UI. */
export function Sheet({
  title,
  onClose,
  children,
  footer,
}: {
  title: string;
  onClose: () => void;
  children: ReactNode;
  footer?: ReactNode;
}) {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  return (
    <div className="sheet-backdrop" onPointerDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="sheet" role="dialog" aria-label={title}>
        <div className="sheet-grip" />
        <div className="sheet-head">
          <h2>{title}</h2>
          <button className="icon-btn" onClick={onClose} aria-label="Закрыть">
            ✕
          </button>
        </div>
        <div className="sheet-body">{children}</div>
        {footer ? <div className="sheet-foot">{footer}</div> : null}
      </div>
    </div>
  );
}

/** Подтверждение действия (удаление и т.п.). */
export function Confirm({
  text,
  yesLabel = "Удалить",
  onYes,
  onNo,
}: {
  text: string;
  yesLabel?: string;
  onYes: () => void;
  onNo: () => void;
}) {
  return (
    <div className="sheet-backdrop" onPointerDown={(e) => e.target === e.currentTarget && onNo()}>
      <div className="sheet confirm" role="alertdialog">
        <p className="confirm-text">{text}</p>
        <div className="confirm-row">
          <button className="btn ghost" onClick={onNo}>
            Отмена
          </button>
          <button className="btn danger" onClick={onYes}>
            {yesLabel}
          </button>
        </div>
      </div>
    </div>
  );
}

/** Строка-поле формы. */
export function Field({
  label,
  children,
}: {
  label: string;
  children: ReactNode;
}) {
  return (
    <label className="field">
      <span className="field-label">{label}</span>
      {children}
    </label>
  );
}
