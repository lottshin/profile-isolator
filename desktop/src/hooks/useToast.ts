import { useCallback, useEffect, useRef, useState } from "react";
import type { ToastMessage } from "../types/api";

export function useToast() {
  const [toast, setToast] = useState<ToastMessage | null>(null);
  const timerRef = useRef<number | null>(null);
  const seqRef = useRef(0);

  const dismiss = useCallback(() => {
    if (timerRef.current != null) {
      window.clearTimeout(timerRef.current);
      timerRef.current = null;
    }
    setToast(null);
  }, []);

  const flash = useCallback(
    (kind: ToastMessage["kind"], text: string, ms = 3200) => {
      if (timerRef.current != null) {
        window.clearTimeout(timerRef.current);
      }
      seqRef.current += 1;
      setToast({ id: seqRef.current, kind, text });
      timerRef.current = window.setTimeout(() => {
        setToast(null);
        timerRef.current = null;
      }, ms);
    },
    []
  );

  useEffect(() => {
    return () => {
      if (timerRef.current != null) {
        window.clearTimeout(timerRef.current);
      }
    };
  }, []);

  return { toast, flash, dismiss };
}
