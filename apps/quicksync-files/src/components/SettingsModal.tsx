import React, { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { X } from "lucide-react";
import { AppSettings, DensityMode, ThemeMode } from "../types";

const ACCENTS = ["#0078d4", "#0099bc", "#107c10", "#8764b8", "#e3008c", "#ff8c00"];

interface Props {
  settings: AppSettings;
  systemThreads: number;
  onChange: (next: AppSettings) => void;
  onClose: () => void;
}

export const SettingsModal: React.FC<Props> = ({ settings, systemThreads, onChange, onClose }) => {
  const [isDefaultFM, setIsDefaultFM] = useState<boolean>(false);
  const [hookMsg, setHookMsg] = useState<string>("");

  useEffect(() => {
    invoke<boolean>("is_default_file_manager")
      .then(setIsDefaultFM)
      .catch(() => {});
  }, []);

  const toggleDefaultFM = async (enable: boolean) => {
    try {
      const res = await invoke<boolean>("set_default_file_manager", { enable });
      setIsDefaultFM(res);
      setHookMsg(
        res
          ? "Registered! Opening folders from the shell will now route into Quick Sync Files."
          : "Restored default Windows Explorer folder handler."
      );
    } catch (e) {
      setHookMsg(String(e));
    }
  };

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal-card" onClick={(e) => e.stopPropagation()}>
        <div className="modal-header">
          <span>Quick Sync Files — Settings & Customization</span>
          <button className="icon-btn" onClick={onClose}>
            <X size={16} />
          </button>
        </div>

        <div className="modal-body">
          {/* Theme */}
          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
            <div>
              <div style={{ fontWeight: 500 }}>App Theme</div>
              <div style={{ fontSize: 12, color: "var(--text-secondary)" }}>
                Follow your OS theme or pick Light / Dark
              </div>
            </div>
            <select
              className="btn"
              value={settings.theme}
              onChange={(e) => onChange({ ...settings, theme: e.target.value as ThemeMode })}
            >
              <option value="system">System</option>
              <option value="dark">Dark</option>
              <option value="light">Light</option>
            </select>
          </div>

          {/* Accent Color */}
          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
            <div style={{ fontWeight: 500 }}>Accent Color</div>
            <div style={{ display: "flex", gap: 8 }}>
              {ACCENTS.map((c) => (
                <button
                  key={c}
                  onClick={() => onChange({ ...settings, accent: c })}
                  style={{
                    width: 22,
                    height: 22,
                    borderRadius: "50%",
                    background: c,
                    border: settings.accent === c ? "2px solid var(--text-primary)" : "none",
                    cursor: "pointer",
                  }}
                />
              ))}
            </div>
          </div>

          {/* Density */}
          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
            <div style={{ fontWeight: 500 }}>List Density</div>
            <select
              className="btn"
              value={settings.density}
              onChange={(e) => onChange({ ...settings, density: e.target.value as DensityMode })}
            >
              <option value="comfortable">Comfortable</option>
              <option value="compact">Compact</option>
            </select>
          </div>

          {/* Hidden Files */}
          <label style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
            <span style={{ fontWeight: 500 }}>Show Hidden & System Files</span>
            <input
              type="checkbox"
              checked={settings.showHidden}
              onChange={(e) => onChange({ ...settings, showHidden: e.target.checked })}
            />
          </label>

          {/* Engine Defaults */}
          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
            <div>
              <div style={{ fontWeight: 500 }}>Quick Sync Worker Threads</div>
              <div style={{ fontSize: 12, color: "var(--text-secondary)" }}>
                Auto-detected max: {systemThreads} logical cores
              </div>
            </div>
            <input
              type="number"
              min={1}
              max={systemThreads}
              className="btn"
              style={{ width: 72 }}
              value={settings.threads}
              onChange={(e) =>
                onChange({
                  ...settings,
                  threads: Math.max(1, Math.min(systemThreads, Number(e.target.value) || systemThreads)),
                })
              }
            />
          </div>

          <label style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
            <div>
              <div style={{ fontWeight: 500 }}>BLAKE3 Verify Cross-Drive Moves</div>
              <div style={{ fontSize: 12, color: "var(--text-secondary)" }}>
                Verify destination integrity before removing source files
              </div>
            </div>
            <input
              type="checkbox"
              checked={settings.verifyMoves}
              onChange={(e) => onChange({ ...settings, verifyMoves: e.target.checked })}
            />
          </label>

          {/* Windows Default File Manager Hook */}
          <div
            style={{
              padding: 12,
              borderRadius: 8,
              background: "var(--bg-card)",
              border: "1px solid var(--border-subtle)",
            }}
          >
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
              <div>
                <div style={{ fontWeight: 600 }}>Set as Default File Manager (Windows)</div>
                <div style={{ fontSize: 11.5, color: "var(--text-secondary)", marginTop: 2 }}>
                  Routes folder opens into Quick Sync Files via HKCU (no admin required, 100% reversible).
                </div>
              </div>
              <input
                type="checkbox"
                checked={isDefaultFM}
                onChange={(e) => toggleDefaultFM(e.target.checked)}
              />
            </div>
            {hookMsg && (
              <div style={{ marginTop: 8, fontSize: 11.5, color: "var(--accent)" }}>{hookMsg}</div>
            )}
          </div>
        </div>

        <div className="modal-footer">
          <button className="btn btn-primary" onClick={onClose}>
            Done
          </button>
        </div>
      </div>
    </div>
  );
};
