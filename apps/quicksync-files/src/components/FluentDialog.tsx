import React, { useEffect, useState } from "react";
import { X } from "lucide-react";

export interface DialogConfig {
  type: "confirm" | "prompt";
  title: string;
  message?: string;
  defaultValue?: string;
  confirmLabel?: string;
  danger?: boolean;
  onConfirm: (value?: string) => void;
}

interface Props {
  dialog: DialogConfig;
  onClose: () => void;
}

export const FluentDialog: React.FC<Props> = ({ dialog, onClose }) => {
  const [value, setValue] = useState(dialog.defaultValue || "");

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
      if (e.key === "Enter" && dialog.type === "confirm") {
        dialog.onConfirm();
        onClose();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [dialog, onClose]);

  const submit = () => {
    if (dialog.type === "prompt") {
      if (!value.trim()) return;
      dialog.onConfirm(value.trim());
    } else {
      dialog.onConfirm();
    }
    onClose();
  };

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div
        className="modal-card"
        style={{ width: 420 }}
        onClick={(e) => e.stopPropagation()}
      >
        <div className="modal-header">
          <span>{dialog.title}</span>
          <button className="icon-btn" onClick={onClose}>
            <X size={15} />
          </button>
        </div>

        <div className="modal-body">
          {dialog.message && (
            <div style={{ fontSize: 13, color: "var(--text-secondary)", lineHeight: 1.45 }}>
              {dialog.message}
            </div>
          )}
          {dialog.type === "prompt" && (
            <input
              autoFocus
              className="btn"
              style={{
                textAlign: "left",
                width: "100%",
                padding: "8px 10px",
                outline: "1px solid var(--accent)",
              }}
              value={value}
              onChange={(e) => setValue(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") submit();
              }}
            />
          )}
        </div>

        <div className="modal-footer">
          <button className="btn" onClick={onClose}>
            Cancel
          </button>
          <button
            className="btn btn-primary"
            style={dialog.danger ? { background: "#d13438" } : undefined}
            onClick={submit}
          >
            {dialog.confirmLabel || "OK"}
          </button>
        </div>
      </div>
    </div>
  );
};
