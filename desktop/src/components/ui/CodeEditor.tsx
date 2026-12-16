import { useMemo, useRef, type KeyboardEvent } from "react";
import type { FileValidation } from "../../types/api";
import { useI18n } from "../../i18n";
import { AlertIcon, CheckIcon } from "./Icons";

interface CodeEditorProps {
  id?: string;
  value: string;
  onChange: (next: string) => void;
  readOnly?: boolean;
  fileName: string;
  validation?: FileValidation | null;
  dirty?: boolean;
  placeholder?: string;
}

export function CodeEditor({
  id,
  value,
  onChange,
  readOnly = false,
  fileName,
  validation,
  dirty = false,
  placeholder,
}: CodeEditorProps) {
  const { dict, fmt } = useI18n();
  const gutterRef = useRef<HTMLDivElement | null>(null);
  const textareaRef = useRef<HTMLTextAreaElement | null>(null);

  const lineCount = useMemo(() => Math.max(14, value.split("\n").length), [value]);

  const handleScroll = () => {
    if (gutterRef.current && textareaRef.current) {
      gutterRef.current.scrollTop = textareaRef.current.scrollTop;
    }
  };

  const handleKeyDown = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    if (readOnly) return;
    if (e.key === "Tab") {
      e.preventDefault();
      const el = e.currentTarget;
      const start = el.selectionStart;
      const end = el.selectionEnd;
      const next = `${value.slice(0, start)}  ${value.slice(end)}`;
      onChange(next);
      window.requestAnimationFrame(() => {
        el.selectionStart = start + 2;
        el.selectionEnd = start + 2;
      });
    }
  };

  const isInvalid = Boolean(validation && !validation.valid);

  return (
    <div className={`code-well${isInvalid ? " invalid" : ""}${readOnly ? " readonly" : ""}`}>
      <div className="code-well-body">
        <div ref={gutterRef} className="code-gutter" aria-hidden="true">
          {Array.from({ length: lineCount }, (_, idx) => {
            const lineNum = idx + 1;
            const isErrLine = isInvalid && validation?.line === lineNum;
            return (
              <div key={lineNum} className={`code-gutter-line${isErrLine ? " err" : ""}`}>
                {lineNum}
              </div>
            );
          })}
        </div>
        <textarea
          ref={textareaRef}
          id={id}
          className="code-textarea"
          data-scroll=""
          value={value}
          onChange={(e) => onChange(e.target.value)}
          onScroll={handleScroll}
          onKeyDown={handleKeyDown}
          readOnly={readOnly}
          spellCheck={false}
          autoCorrect="off"
          autoCapitalize="off"
          placeholder={placeholder}
          aria-label={fileName}
        />
      </div>

      <div className="code-well-foot">
        <div className="code-well-foot-left">
          <span className="mono">{fileName}</span>
          {dirty && <span className="pill-badge pill-warn">{dict.common.unsaved}</span>}
        </div>
        <div className="code-well-foot-right">
          {validation &&
            (validation.valid ? (
              <span className="code-status-ok">
                <CheckIcon size={12} />
                {fmt(dict.inspector.rawValidationOk, { fmt: validation.format.toUpperCase() })}
              </span>
            ) : (
              <span className="code-status-err" title={validation.error ?? ""}>
                <AlertIcon size={12} />
                {validation.line
                  ? fmt(dict.inspector.rawValidationErr, {
                      line: validation.line,
                      err: validation.error ?? dict.common.invalid,
                    })
                  : fmt(dict.inspector.rawValidationErrNoLine, {
                      err: validation.error ?? dict.common.invalid,
                    })}
              </span>
            ))}
          <span className="tabular mono code-lines-count">
            {fmt(dict.common.linesCount, { count: value.split("\n").length })}
          </span>
        </div>
      </div>
    </div>
  );
}
