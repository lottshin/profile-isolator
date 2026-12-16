import type { ConfirmOptions } from "../../types/api";
import { useI18n } from "../../i18n";
import { Modal } from "./Modal";

interface ConfirmDialogProps {
  options: ConfirmOptions | null;
  onCancel: () => void;
  onConfirm: () => void;
  busy?: boolean;
}

export function ConfirmDialog({ options, onCancel, onConfirm, busy }: ConfirmDialogProps) {
  const { dict } = useI18n();

  return (
    <Modal
      id="confirm-dialog"
      open={Boolean(options)}
      onClose={onCancel}
      title={options?.title ?? ""}
      footer={
        <>
          <button
            id="btn-confirm-cancel"
            type="button"
            className="btn btn-soft"
            onClick={onCancel}
            disabled={busy}
          >
            {options?.cancelLabel ?? dict.common.cancel}
          </button>
          <button
            id="btn-confirm-accept"
            type="button"
            className={`btn ${options?.danger ? "btn-danger" : "btn-primary"}`}
            onClick={onConfirm}
            disabled={busy}
            autoFocus
          >
            {options?.confirmLabel ?? dict.common.confirm}
          </button>
        </>
      }
    >
      {options && (
        <div className="confirm-body">
          <p className="confirm-message">{options.message}</p>
          {options.detail && (
            <pre className="confirm-detail mono" data-scroll="">
              {options.detail}
            </pre>
          )}
        </div>
      )}
    </Modal>
  );
}
