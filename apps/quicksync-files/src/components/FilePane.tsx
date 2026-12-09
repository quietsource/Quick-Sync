import React from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  File,
  Folder,
  HardDrive,
  Monitor,
  Download,
  FileText,
  Image as ImageIcon,
  Film,
  Music,
  Home,
} from "lucide-react";
import {
  DriveInfo,
  FileEntry,
  QuickAccessItem,
  TagStore,
  ViewMode,
  formatBytes,
  formatDate,
} from "../types";

interface Props {
  paneIndex: number;
  path: string;
  entries: FileEntry[];
  selected: string[];
  focused: boolean;
  isMultiPane: boolean;
  viewMode: ViewMode;
  search: string;
  drives: DriveInfo[];
  quickAccess: QuickAccessItem[];
  pinnedItems: QuickAccessItem[];
  tagStore: TagStore;
  style: React.CSSProperties;
  onFocus: () => void;
  onNavigate: (nextPath: string) => void;
  onSelect: (paths: string[]) => void;
  onContextMenu: (x: number, y: number, target: FileEntry | null) => void;
}

function QuickAccessIcon({ id, size = 18 }: { id: string; size?: number }) {
  switch (id) {
    case "desktop":
      return <Monitor size={size} color="#38bdf8" fill="#38bdf828" />;
    case "downloads":
      return <Download size={size} color="#2dd4bf" />;
    case "documents":
      return <FileText size={size} color="#94a3b8" fill="#94a3b830" />;
    case "pictures":
      return <ImageIcon size={size} color="#60a5fa" fill="#60a5fa28" />;
    case "videos":
      return <Film size={size} color="#a78bfa" fill="#a78bfa28" />;
    case "music":
      return <Music size={size} color="#fb7185" fill="#fb718528" />;
    case "pin-file":
      return <File size={size} color="#cbd5e1" fill="#47556955" />;
    case "pin-folder":
      return <Folder size={size} color="#f5c242" fill="#f5c242" />;
    default:
      return <Home size={size} color="#38bdf8" fill="#38bdf828" />;
  }
}

export const FilePane: React.FC<Props> = ({
  path,
  entries,
  selected,
  focused,
  isMultiPane,
  viewMode,
  search,
  drives,
  quickAccess,
  pinnedItems,
  tagStore,
  style,
  onFocus,
  onNavigate,
  onSelect,
  onContextMenu,
}) => {
  const filtered = search.trim()
    ? entries.filter((e) => e.name.toLowerCase().includes(search.toLowerCase()))
    : entries;

  const taggedPaths = path.startsWith("tag:")
    ? Object.entries(tagStore.assignments)
        .filter(([, ids]) => ids.includes(path.slice(4)))
        .map(([p]) => p)
    : [];

  return (
    <div
      className={`pane-box ${isMultiPane && focused ? "focused-multi" : ""}`}
      style={style}
      onMouseDown={onFocus}
      onContextMenu={(e) => {
        e.preventDefault();
        onFocus();
        onContextMenu(e.clientX, e.clientY, null);
      }}
    >
      {isMultiPane && (
        <div className="pane-mini-header">
          <span
            style={{
              overflow: "hidden",
              textOverflow: "ellipsis",
              whiteSpace: "nowrap",
              fontWeight: focused ? 600 : 400,
              color: focused ? "var(--text-primary)" : "var(--text-secondary)",
            }}
          >
            {path || "Home"}
          </span>
          {focused && (
            <span style={{ fontSize: 10.5, color: "var(--accent)", fontWeight: 600 }}>
              ACTIVE
            </span>
          )}
        </div>
      )}

      <div className="pane-scroll">
        {path === "" ? (
          <>
            <div className="home-section">
              <h3>Drives & Storage</h3>
              <div className="drives-grid">
                {drives.map((d) => {
                  const pct = d.total_bytes > 0 ? (d.used_bytes / d.total_bytes) * 100 : 0;
                  return (
                    <div
                      key={d.mount_point}
                      className="drive-card"
                      onClick={() => onNavigate(d.mount_point)}
                    >
                      <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
                        <HardDrive size={22} color="var(--accent)" />
                        <div>
                          <div style={{ fontWeight: 600 }}>{d.name}</div>
                          <div style={{ fontSize: 11.5, color: "var(--text-secondary)" }}>
                            {d.file_system} · {d.is_removable ? "Removable" : "Fixed"}
                          </div>
                        </div>
                      </div>
                      <div className="drive-bar">
                        <div
                          className={`drive-bar-fill ${pct > 90 ? "warn" : ""}`}
                          style={{ width: `${pct}%` }}
                        />
                      </div>
                      <div style={{ fontSize: 11.5, color: "var(--text-secondary)" }}>
                        {formatBytes(d.available_bytes)} free of {formatBytes(d.total_bytes)}
                      </div>
                    </div>
                  );
                })}
              </div>
            </div>

            <div className="home-section">
              <h3>Quick Access</h3>
              <div className="drives-grid">
                {quickAccess.map((q) => (
                  <div key={q.id} className="drive-card" onClick={() => onNavigate(q.path)}>
                    <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
                      <QuickAccessIcon id={q.id} size={20} />
                      <div>
                        <div style={{ fontWeight: 500 }}>{q.label}</div>
                        <div style={{ fontSize: 11, color: "var(--text-muted)" }}>{q.path}</div>
                      </div>
                    </div>
                  </div>
                ))}
              </div>
            </div>

            {pinnedItems.length > 0 && (
              <div className="home-section">
                <h3>Pinned Items</h3>
                <div className="drives-grid">
                  {pinnedItems.map((p) => {
                    const isFile = p.id === "pin-file";
                    return (
                      <div
                        key={p.path}
                        className="drive-card"
                        onClick={() => {
                          if (isFile) invoke("open_item", { path: p.path });
                          else onNavigate(p.path);
                        }}
                        onContextMenu={(e) => {
                          e.preventDefault();
                          e.stopPropagation();
                          onFocus();
                          onContextMenu(e.clientX, e.clientY, {
                            name: p.label,
                            path: p.path,
                            is_dir: !isFile,
                            size: 0,
                            modified_ms: 0,
                            extension: "",
                            is_hidden: false,
                          });
                        }}
                      >
                        <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
                          <QuickAccessIcon id={p.id} size={20} />
                          <div style={{ minWidth: 0 }}>
                            <div style={{ fontWeight: 500, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                              {p.label}
                            </div>
                            <div style={{ fontSize: 11, color: "var(--text-muted)", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                              {p.path}
                            </div>
                          </div>
                        </div>
                      </div>
                    );
                  })}
                </div>
              </div>
            )}
          </>
        ) : path.startsWith("tag:") ? (
          <div>
            <h3 style={{ marginBottom: 12 }}>Tagged Items</h3>
            {taggedPaths.length === 0 ? (
              <div style={{ color: "var(--text-muted)" }}>
                No files or folders have this tag yet. Right-click any item → Tags to tag it.
              </div>
            ) : (
              taggedPaths.map((p) => (
                <div
                  key={p}
                  className="nav-item"
                  onClick={() => {
                    const parent = p.slice(0, Math.max(p.lastIndexOf("\\"), p.lastIndexOf("/")));
                    if (parent) onNavigate(parent);
                  }}
                >
                  <File size={15} />
                  <span>{p}</span>
                </div>
              ))
            )}
          </div>
        ) : viewMode === "details" ? (
          <table className="file-table">
            <thead>
              <tr>
                <th>Name</th>
                <th style={{ width: 155 }}>Date modified</th>
                <th style={{ width: 115 }}>Type</th>
                <th style={{ width: 90 }}>Size</th>
                <th style={{ width: 70 }}>Tags</th>
              </tr>
            </thead>
            <tbody>
              {filtered.map((entry) => {
                const isSel = selected.includes(entry.path);
                const entryTagIds = tagStore.assignments[entry.path] || [];
                const fileType = entry.is_dir
                  ? "File folder"
                  : entry.extension
                  ? `${entry.extension.toUpperCase()} File`
                  : "File";
                return (
                  <tr
                    key={entry.path}
                    className={`file-row ${isSel ? "selected" : ""}`}
                    onClick={(e) => {
                      onFocus();
                      if (e.ctrlKey) {
                        onSelect(
                          selected.includes(entry.path)
                            ? selected.filter((x) => x !== entry.path)
                            : [...selected, entry.path]
                        );
                      } else {
                        onSelect([entry.path]);
                      }
                    }}
                    onDoubleClick={() => {
                      if (entry.is_dir) onNavigate(entry.path);
                      else invoke("open_item", { path: entry.path });
                    }}
                    onContextMenu={(e) => {
                      e.preventDefault();
                      e.stopPropagation();
                      onFocus();
                      if (!selected.includes(entry.path)) onSelect([entry.path]);
                      onContextMenu(e.clientX, e.clientY, entry);
                    }}
                  >
                    <td style={{ display: "flex", alignItems: "center", gap: 9, height: "var(--row-height)" }}>
                      {entry.is_dir ? (
                        <Folder size={17} color="#f5c242" fill="#f5c242" strokeWidth={1.5} />
                      ) : (
                        <File size={15} color="#cbd5e1" fill="#47556955" />
                      )}
                      <span>{entry.name}</span>
                    </td>
                    <td style={{ color: "var(--text-secondary)", fontSize: 12 }}>
                      {formatDate(entry.modified_ms)}
                    </td>
                    <td style={{ color: "var(--text-secondary)", fontSize: 12 }}>{fileType}</td>
                    <td style={{ color: "var(--text-secondary)", fontSize: 12 }}>
                      {entry.is_dir ? "" : formatBytes(entry.size)}
                    </td>
                    <td>
                      <div style={{ display: "flex", gap: 4 }}>
                        {entryTagIds.map((id) => {
                          const def = tagStore.tags.find((t) => t.id === id);
                          return def ? (
                            <span
                              key={id}
                              className="tag-dot"
                              style={{ background: def.color }}
                              title={def.name}
                            />
                          ) : null;
                        })}
                      </div>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        ) : (
          <div className="file-grid">
            {filtered.map((entry) => {
              const isSel = selected.includes(entry.path);
              return (
                <div
                  key={entry.path}
                  className={`grid-card ${isSel ? "selected" : ""}`}
                  onClick={() => {
                    onFocus();
                    onSelect([entry.path]);
                  }}
                  onDoubleClick={() => {
                    if (entry.is_dir) onNavigate(entry.path);
                    else invoke("open_item", { path: entry.path });
                  }}
                  onContextMenu={(e) => {
                    e.preventDefault();
                    e.stopPropagation();
                    onFocus();
                    if (!selected.includes(entry.path)) onSelect([entry.path]);
                    onContextMenu(e.clientX, e.clientY, entry);
                  }}
                >
                  {entry.is_dir ? (
                    <Folder size={38} color="#f5c242" fill="#f5c242" strokeWidth={1.4} />
                  ) : (
                    <File size={34} color="#cbd5e1" fill="#47556955" />
                  )}
                  <span className="grid-card-name">{entry.name}</span>
                </div>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
};
