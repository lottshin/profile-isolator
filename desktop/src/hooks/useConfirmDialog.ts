import { useCallback, useState } from "react";
import type { ConfirmOptions, ToastMessage } from "../types/api";
import { formatInvokeError } from "../lib/format";

export function useConfirmDialog(
  flash: (kind: ToastMessage["kind"], text: string, ms?: number) => void
) {
  const [confirmState, setConfirmState] = useState<{
    options: ConfirmOptions;
    onConfirm: () => Promise<void>;
  } | null>(null);
  const [confirmBusy, setConfirmBusy] = useState(false);

  const requestConfirm = useCallback(
    (options: ConfirmOptions, onConfirm: () => Promise<void>) => {
      setConfirmState({ options, onConfirm });
    },
    []
  );

  const cancelConfirm = useCallback(() => {
    if (!confirmBusy) setConfirmState(null);
  }, [confirmBusy]);

  const acceptConfirm = useCallback(async () => {
    if (!confirmState) return;
    try {
      setConfirmBusy(true);
      await confirmState.onConfirm();
      setConfirmState(null);
    } catch (err) {
      flash("error", formatInvokeError(err));
    } finally {
      setConfirmBusy(false);
    }
  }, [confirmState, flash]);

  return {
    isConfirmOpen: Boolean(confirmState),
    requestConfirm,
    dialogProps: {
      options: confirmState?.options ?? null,
      busy: confirmBusy,
      onCancel: cancelConfirm,
      onConfirm: acceptConfirm,
    },
  };
}
