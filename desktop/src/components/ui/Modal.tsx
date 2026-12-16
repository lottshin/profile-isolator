import { useEffect, type ReactNode } from "react";
import { useI18n } from "../../i18n";
import { CloseIcon } from "./Icons";

interface ModalProps {
  open: boolean;
  onClose: () => void;
  title: string;
  subtitle?: string;
  variant?: "default" | "wide";
  footer?: ReactNode;
  children: ReactNode;
  id?: string;
}

export function Modal({
  open,
  onClose,
  title,
  subtitle,
  variant = "default",
  footer,
  children,
  id,
}: ModalProps) {
  const { dict } = useI18n();

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        onClose();
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [open, onClose]);

  if (!open) return null;

  return (
    <div
      id={id}
      className="modal-scrim"
      role="dialog"
      aria-modal="true"
      aria-labelledby={id ? `${id}-title` : undefined}
      onClick={onClose}
    >
      <div
        className={`modal-card${variant === "wide" ? " wide" : ""}`}
        onClick={(e) => e.stopPropagation()}
      >
        <div className="modal-header">
          <div className="modal-header-copy">
            <h2 id={id ? `${id}-title` : undefined} className="modal-title">
              {title}
            </h2>
            {subtitle && <p className="modal-subtitle">{subtitle}</p>}
          </div>
          <button
            type="button"
            className="btn-icon-ghost"
            onClick={onClose}
            aria-label={dict.common.closeDialog}
          >
            <CloseIcon size={16} />
          </button>
        </div>
        <div className="modal-body" data-scroll="">
          {children}
        </div>
        {footer && <div className="modal-footer">{footer}</div>}
      </div>
    </div>
  );
}
