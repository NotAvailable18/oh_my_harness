import { useEffect } from "react";
import { createPortal } from "react-dom";

/** Просмотр фото поверх окна: клик по картинке в таймлайне открывает оверлей.
 *  Закрытие: клик по фону, Esc или крестик. Само фото клик не закрывает. */
export default function PhotoLightbox({
  url,
  name,
  onClose,
}: {
  url: string;
  name: string;
  onClose: () => void;
}) {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  return createPortal(
    <div
      className="photo-lightbox"
      role="button"
      aria-label="Закрыть просмотр фото"
      title="клик или Esc — закрыть"
      onClick={onClose}
    >
      <img src={url} alt={name} onClick={(e) => e.stopPropagation()} />
      <span className="photo-lightbox-name">
        {name}
        <button
          className="photo-lightbox-close"
          title="закрыть"
          onClick={(e) => {
            e.stopPropagation();
            onClose();
          }}
        >
          ✕
        </button>
      </span>
    </div>,
    document.body,
  );
}