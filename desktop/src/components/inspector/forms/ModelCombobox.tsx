import {
  Fragment,
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
  type FocusEvent as ReactFocusEvent,
  type KeyboardEvent as ReactKeyboardEvent,
} from "react";
import { useI18n } from "../../../i18n";
import { CheckIcon, ChevronDownIcon, RefreshIcon } from "../../ui/Icons";

const MAX_VISIBLE_OPTIONS = 120;

export interface ModelComboboxProps {
  id: string;
  label: string;
  value: string;
  onChange: (next: string) => void;
  placeholder?: string;
  models?: readonly string[];
  presetModels?: readonly string[];
  fetchingModels?: boolean;
  onFetchModels?: () => void;
  disabled?: boolean;
  small?: boolean;
  showFetchButton?: boolean;
  menuAlign?: "left" | "right";
}

interface ModelOption {
  value: string;
  isPreset: boolean;
}

export function ModelCombobox({
  id,
  label,
  value,
  onChange,
  placeholder,
  models = [],
  presetModels = [],
  fetchingModels = false,
  onFetchModels,
  disabled = false,
  small = false,
  showFetchButton = !small,
  menuAlign = "left",
}: ModelComboboxProps) {
  const { dict, fmt } = useI18n();
  const listboxId = useId();
  const containerRef = useRef<HTMLDivElement | null>(null);
  const inputRef = useRef<HTMLInputElement | null>(null);
  const listRef = useRef<HTMLDivElement | null>(null);
  const pointerInsideRef = useRef(false);

  const [open, setOpen] = useState(false);
  const [showAll, setShowAll] = useState(false);
  const [activeIndex, setActiveIndex] = useState(-1);

  const hasFetched = models.length > 0;

  // Fetched endpoint models come first; unique preset models follow for quick fallback selection
  const allOptions = useMemo<ModelOption[]>(() => {
    const seen = new Set<string>();
    const out: ModelOption[] = [];
    for (const raw of models) {
      const item = raw.trim();
      if (!item || seen.has(item)) continue;
      seen.add(item);
      out.push({ value: item, isPreset: false });
    }
    for (const raw of presetModels) {
      const item = raw.trim();
      if (!item || seen.has(item)) continue;
      seen.add(item);
      out.push({ value: item, isPreset: true });
    }
    return out;
  }, [models, presetModels]);

  const query = showAll ? "" : value.trim().toLowerCase();

  const filtered = useMemo(() => {
    if (!query) return allOptions;
    return allOptions.filter((opt) => opt.value.toLowerCase().includes(query));
  }, [allOptions, query]);

  const visible = useMemo(() => filtered.slice(0, MAX_VISIBLE_OPTIONS), [filtered]);
  const truncated = filtered.length > MAX_VISIBLE_OPTIONS;

  useEffect(() => {
    const clearPointer = () => {
      pointerInsideRef.current = false;
    };
    window.addEventListener("mouseup", clearPointer);
    window.addEventListener("pointerup", clearPointer);
    window.addEventListener("pointercancel", clearPointer);
    return () => {
      window.removeEventListener("mouseup", clearPointer);
      window.removeEventListener("pointerup", clearPointer);
      window.removeEventListener("pointercancel", clearPointer);
    };
  }, []);

  useEffect(() => {
    if (disabled && open) {
      setOpen(false);
      setShowAll(false);
    }
  }, [disabled, open]);

  useEffect(() => {
    if (!open) return;
    if (visible.length === 0) {
      setActiveIndex(-1);
    } else if (activeIndex >= visible.length) {
      setActiveIndex(0);
    }
  }, [open, visible.length, activeIndex]);

  useEffect(() => {
    if (!open || activeIndex < 0 || !listRef.current) return;
    const el = listRef.current.querySelector<HTMLElement>(
      `[data-option-index="${activeIndex}"]`
    );
    el?.scrollIntoView({ block: "nearest" });
  }, [open, activeIndex]);

  useEffect(() => {
    if (!open) return;
    const onMouseDown = (e: MouseEvent) => {
      if (containerRef.current && !containerRef.current.contains(e.target as Node)) {
        pointerInsideRef.current = false;
        setOpen(false);
        setShowAll(false);
      }
    };
    const onKeyDownCapture = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        setOpen(false);
        setShowAll(false);
      }
    };
    document.addEventListener("mousedown", onMouseDown);
    document.addEventListener("keydown", onKeyDownCapture, true);
    return () => {
      document.removeEventListener("mousedown", onMouseDown);
      document.removeEventListener("keydown", onKeyDownCapture, true);
    };
  }, [open]);

  const selectOption = (next: string) => {
    onChange(next);
    setOpen(false);
    setShowAll(false);
    setActiveIndex(-1);
    inputRef.current?.focus();
  };

  const handleToggleMenu = () => {
    if (disabled) return;
    if (open) {
      setOpen(false);
      setShowAll(false);
      return;
    }
    setShowAll(true);
    setOpen(true);
    const currentIdx = allOptions.findIndex((o) => o.value === value.trim());
    setActiveIndex(currentIdx >= 0 && currentIdx < MAX_VISIBLE_OPTIONS ? currentIdx : 0);
    inputRef.current?.focus();
    if (!hasFetched && allOptions.length === 0 && onFetchModels && !fetchingModels) {
      onFetchModels();
    }
  };

  const handleFetchClick = () => {
    if (disabled || fetchingModels || !onFetchModels) return;
    setShowAll(true);
    setOpen(true);
    onFetchModels();
  };

  const handleKeyDown = (e: ReactKeyboardEvent<HTMLInputElement>) => {
    if (e.nativeEvent.isComposing) return;
    if (e.key === "ArrowDown") {
      e.preventDefault();
      if (!open) {
        setShowAll(true);
        setOpen(true);
        setActiveIndex(allOptions.length > 0 ? 0 : -1);
      } else if (visible.length > 0) {
        setActiveIndex((prev) => (prev + 1) % visible.length);
      }
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      if (!open) {
        setShowAll(true);
        setOpen(true);
        const maxLen = Math.min(allOptions.length, MAX_VISIBLE_OPTIONS);
        setActiveIndex(maxLen > 0 ? maxLen - 1 : -1);
      } else if (visible.length > 0) {
        setActiveIndex((prev) => (prev <= 0 ? visible.length - 1 : prev - 1));
      }
    } else if (e.key === "Enter") {
      if (e.metaKey || e.ctrlKey || e.altKey) return;
      if (open && activeIndex >= 0 && activeIndex < visible.length) {
        e.preventDefault();
        selectOption(visible[activeIndex].value);
      } else if (open && visible.length === 0) {
        e.preventDefault();
        setOpen(false);
        setShowAll(false);
      }
    } else if (e.key === "Escape") {
      if (open) {
        e.preventDefault();
        e.stopPropagation();
        e.nativeEvent.stopPropagation();
        setOpen(false);
        setShowAll(false);
      }
    }
  };

  const handleContainerBlur = (e: ReactFocusEvent<HTMLDivElement>) => {
    if (pointerInsideRef.current) {
      return;
    }
    if (
      e.relatedTarget &&
      containerRef.current &&
      containerRef.current.contains(e.relatedTarget as Node)
    ) {
      return;
    }
    setOpen(false);
    setShowAll(false);
  };

  const inlineFetchVisible = Boolean(onFetchModels && showFetchButton);
  const firstPresetIdx = hasFetched ? visible.findIndex((o) => o.isPreset) : -1;

  return (
    <div className="field">
      <label htmlFor={id} className="field-label">
        {label}
      </label>

      <div
        ref={containerRef}
        className={`model-combobox popover-anchor${open ? " open" : ""}`}
        onMouseDown={() => {
          pointerInsideRef.current = true;
        }}
        onBlur={handleContainerBlur}
      >
        <div
          className={`model-combobox-control${small ? " small" : ""}${
            inlineFetchVisible ? " has-two-btns" : ""
          }`}
        >
          <input
            ref={inputRef}
            id={id}
            type="text"
            role="combobox"
            aria-expanded={open}
            aria-controls={open ? listboxId : undefined}
            aria-autocomplete="list"
            aria-activedescendant={
              open && activeIndex >= 0 ? `${listboxId}-opt-${activeIndex}` : undefined
            }
            className={`input mono model-combobox-input${small ? " input-sm" : ""}`}
            value={value}
            onChange={(e) => {
              onChange(e.target.value);
              setShowAll(false);
              if (!open) setOpen(true);
              setActiveIndex(0);
            }}
            onFocus={() => {
              if (allOptions.length > 0 && !open) {
                setShowAll(true);
              }
            }}
            onKeyDown={handleKeyDown}
            placeholder={placeholder}
            disabled={disabled}
            autoComplete="off"
            spellCheck={false}
          />

          <div className="model-combobox-actions">
            {inlineFetchVisible && (
              <button
                type="button"
                className="model-combobox-btn"
                onMouseDown={(e) => e.preventDefault()}
                onClick={handleFetchClick}
                disabled={disabled || fetchingModels}
                title={dict.inspector.modelFetchBtn}
                aria-label={dict.inspector.modelFetchBtn}
              >
                <RefreshIcon size={12} className={fetchingModels ? "spin-icon" : undefined} />
              </button>
            )}
            <button
              type="button"
              className="model-combobox-btn"
              onMouseDown={(e) => e.preventDefault()}
              onClick={handleToggleMenu}
              disabled={disabled}
              tabIndex={-1}
              title={dict.inspector.modelToggleMenu}
              aria-label={dict.inspector.modelToggleMenu}
            >
              <ChevronDownIcon
                size={13}
                className={`model-combobox-chevron${open ? " open" : ""}`}
              />
            </button>
          </div>
        </div>

        {open && (
          <div
            ref={listRef}
            id={listboxId}
            role="listbox"
            tabIndex={-1}
            aria-label={label}
            className={`popover-panel model-combobox-menu${
              menuAlign === "right" ? " align-right" : ""
            }${small ? " compact" : ""}`}
            data-scroll=""
          >
            {!hasFetched && (
              <div className="model-combobox-hint-bar">
                <span>
                  {fetchingModels
                    ? dict.inspector.testConnectionTesting
                    : dict.inspector.modelNoFetchedHint}
                </span>
                {onFetchModels && !fetchingModels && (
                  <button
                    type="button"
                    className="text-link-btn"
                    disabled={disabled || fetchingModels}
                    onMouseDown={(e) => e.preventDefault()}
                    onClick={handleFetchClick}
                  >
                    {dict.inspector.modelFetchAction}
                  </button>
                )}
              </div>
            )}

            {visible.length === 0 ? (
              <div className="model-combobox-empty">{dict.inspector.modelNoMatch}</div>
            ) : (
              visible.map((opt, idx) => {
                const selected = opt.value === value.trim();
                const highlighted = idx === activeIndex;
                return (
                  <Fragment key={opt.value}>
                    {idx === firstPresetIdx && (
                      <div className="model-combobox-group-label" role="presentation">
                        {dict.inspector.modelPresetsGroup}
                      </div>
                    )}
                    <button
                      id={`${listboxId}-opt-${idx}`}
                      data-option-index={idx}
                      type="button"
                      role="option"
                      aria-selected={selected}
                      className={`model-combobox-option mono${selected ? " selected" : ""}${
                        highlighted ? " highlighted" : ""
                      }`}
                      onMouseDown={(e) => e.preventDefault()}
                      onMouseEnter={() => setActiveIndex(idx)}
                      onClick={() => selectOption(opt.value)}
                    >
                      <span className="model-combobox-option-text" title={opt.value}>
                        {opt.value}
                      </span>
                      {selected && <CheckIcon size={12} />}
                    </button>
                  </Fragment>
                );
              })
            )}

            {truncated && (
              <div className="model-combobox-footer">
                {fmt(dict.inspector.modelTruncatedHint, {
                  shown: visible.length,
                  total: filtered.length,
                })}
              </div>
            )}
          </div>
        )}
      </div>
    </div>
  );
}
