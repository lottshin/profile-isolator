import type { ToastMessage } from "../../types/api";
import { useI18n } from "../../i18n";
import { AlertIcon, CheckIcon, CloseIcon, InfoIcon } from "./Icons";

interface ToastProps {
  toast: ToastMessage | null;
  onDismiss: () => void;
}

export function Toast({ toast, onDismiss }: ToastProps) {
  const { dict } = useI18n();
  if (!toast) return null;

  return (
    <div id="app-toast" className={`toast-pill ${toast.kind}`} role="status" aria-live="polite">
      <span className="toast-icon">
        {toast.kind === "ok" && <CheckIcon size={15} />}
        {(toast.kind === "error" || toast.kind === "warn") && <AlertIcon size={15} />}
        {toast.kind === "info" && <InfoIcon size={15} />}
      </span>
      <span>{toast.text}</span>
      <button
        type="button"
        className="toast-close"
        onClick={onDismiss}
        aria-label={dict.common.dismissToast}
      >
        <CloseIcon size={12} />
      </button>
    </div>
  );
}
