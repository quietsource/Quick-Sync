import React, { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Folder, HardDrive, ArrowUp, FolderPlus, X } from "lucide-react";
import { DriveInfo, FileEntry, formatBytes } from "../types";

interface Props {
  mode: "move" | "copy";
  sources: string[];
  drives: DriveInfo[];
  initialPath: string;
  defaultVerify: boolean;
  onConfirm: (dest: string, verify: boolean, exclude: string[]) => void;
  onClose: () => void;
}

export const FolderPickerModal: React.FC<Props> = ({
  mode,
  sources,
  drives,
  initialPath,
  defaultVerify,
  onConfirm,
  onClose,
}) => {
  const [currentPath, setCurrentPath] = useState<string>(initialPath || drives[0]?.mount_point || "");
  const [folders, setFolders] = useState<FileEntry[]>([]);
  const [verify, setVerify] = useState<boolean>(mode === "move" ? defaultVerify : false);
  const [excludeText, setExcludeText] = useState<string>("");
  const [newFolderName, setNewFolderName] = useState<string>("");
  const [creating, setCreating] = useState<boolean>(false);

  const loadDir = async (dir: string) => {
    if (!dir) return;
    try {
      const list = await invoke<FileEntry[]>("list_directory", { path: dir, showHidden: false });
      setFolders(list.filter((e) => e.is_dir));
      setCurrentPath(dir);
    } catch {
      // ignore unreadable dirs
    }
  };

  useEffect(() => {
    if (currentPath) loadDir(currentPath);
  }, []);

  const goUp = () => {
    const clean = currentPath.replace(/[\\/]+$/, "");
    const idx = Math.max(clean.lastIndexOf("\\"), clean.lastIndexOf("/"));
    if (idx > 0) {
      let parent = clean.slice(0, idx);
      if (parent.endsWith(":")) parent += "\\";
      loadDir(parent);
    }
  };

  const handleCreateFolder = async () => {
    if (!newFolderName.trim()) return;
    try {
      const created = await invoke<string>("create_folder", {
        parent: currentPath,
        name: newFolderName.trim(),
      });
      setNewFolderName("");
      setCreating(false);
      loadDir(created);
    } catch {
      // ignore
    }
  };

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal-card" onClick={(e) => e.stopPropagation()}>
        <div className="modal-header">
          <span>
            Quick Sync — {mode === "move" ? "Move" : "Copy"} {sources.length} item
            {sources.length > 1 ? "s" : ""} to...
          </span>
          <button className="icon-btn" onClick={onClose}>
            <X size={16} />
          </button>
        </div>

        <div className="modal-body">
          <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
            <button className="icon-btn" onClick={goUp} title="Up one level">
              <ArrowUp size={15} />
            </button>
            <input
              style={{
                flex: 1,
                height: 32,
                padding: "0 10px",
                borderRadius: 6,
                border: "1px solid var(--border-strong)",
                background: "var(--bg-card)",
              }}
              value={currentPath}
              onChange={(e) => setCurrentPath(e.target.value)}
              onKeyDown={(e) => e.key === "Enter" && loadDir(currentPath)}
            />
            <button className="icon-btn" onClick={() => setCreating((v) => !v)} title="New Folder">
              <FolderPlus size={15} />
            </button>
          </div>

          {creating && (
            <div style={{ display: "flex", gap: 6 }}>
              <input
                autoFocus
                placeholder="New folder name..."
                style={{
                  flex: 1,
                  height: 30,
                  padding: "0 8px",
                  borderRadius: 6,
                  border: "1px solid var(--accent)",
                  background: "var(--bg-card)",
                }}
                value={newFolderName}
                onChange={(e) => setNewFolderName(e.target.value)}
                onKeyDown={(e) => e.key === "Enter" && handleCreateFolder()}
              />
              <button className="btn btn-primary" onClick={handleCreateFolder}>
                Create
              </button>
            </div>
          )}

          {/* Drives quick bar */}
          <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
            {drives.map((d) => (
              <button
                key={d.mount_point}
                className="btn"
                style={{ display: "flex", alignItems: "center", gap: 6, fontSize: 12, padding: "4px 10px" }}
                onClick={() => loadDir(d.mount_point)}
              >
                <HardDrive size={13} />
                <span>{d.mount_point}</span>
                <span style={{ color: "var(--text-muted)" }}>
                  ({formatBytes(d.available_bytes)} free)
                </span>
              </button>
            ))}
          </div>

          {/* Folder list */}
          <div
            style={{
              height: 220,
              overflowY: "auto",
              border: "1px solid var(--border-subtle)",
              borderRadius: 8,
              padding: 6,
              background: "var(--bg-card)",
            }}
          >
            {folders.length === 0 ? (
              <div style={{ padding: 16, color: "var(--text-muted)", textAlign: "center" }}>
                No subfolders here — click "{mode === "move" ? "Move Here" : "Copy Here"}" to use this folder.
              </div>
            ) : (
              folders.map((f) => (
                <button
                  key={f.path}
                  className="nav-item"
                  onDoubleClick={() => loadDir(f.path)}
                  onClick={() => loadDir(f.path)}
                >
                  <Folder size={15} color="#eab308" />
                  <span>{f.name}</span>
                </button>
              ))
            )}
          </div>

          {/* Power options */}
          <div style={{ display: "flex", gap: 14, alignItems: "center", flexWrap: "wrap" }}>
            <label style={{ display: "flex", alignItems: "center", gap: 6, fontSize: 12.5 }}>
              <input
                type="checkbox"
                checked={verify}
                onChange={(e) => setVerify(e.target.checked)}
              />
              Verify with BLAKE3
            </label>
            <input
              placeholder="Exclude globs (comma-separated, e.g. /.tools, node_modules)"
              style={{
                flex: 1,
                height: 30,
                padding: "0 8px",
                borderRadius: 6,
                border: "1px solid var(--border-subtle)",
                background: "var(--bg-card)",
                fontSize: 12,
              }}
              value={excludeText}
              onChange={(e) => setExcludeText(e.target.value)}
            />
          </div>
        </div>

        <div className="modal-footer">
          <button className="btn" onClick={onClose}>
            Cancel
          </button>
          <button
            className="btn btn-primary"
            onClick={() => {
              const excludes = excludeText
                .split(",")
                .map((s) => s.trim())
                .filter(Boolean);
              onConfirm(currentPath, verify, excludes);
            }}
          >
            {mode === "move" ? "Move Here with Quick Sync" : "Copy Here with Quick Sync"}
          </button>
        </div>
      </div>
    </div>
  );
};
