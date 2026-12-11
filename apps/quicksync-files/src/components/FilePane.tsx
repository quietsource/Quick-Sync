import React, { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { FileIcon } from "./FileIcon";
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
  RotateCcw,
  Trash2,
} from "lucide-react";
import {
  DriveInfo,
  FileEntry,
  QuickAccessItem,
  TagStore,
  TrashEntry,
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
  trashEntries: TrashEntry[];
  style: React.CSSProperties;
  isDraggingItems: boolean;
  onFocus: () => void;
  onNavigate: (nextPath: string) => void;
  onSelect: (paths: string[]) => void;
  onContextMenu: (x: number, y: number, target: FileEntry | null) => void;
  onStartItemDrag: (paths: string[], clientX: number, clientY: number) => void;
  onDropIntoDir: (destDir: string) => void;
  onRestoreTrash: (ids: string[]) => void;
  onPurgeTrash: (ids: string[]) => void;
  onEmptyTrash: () => void;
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
  trashEntries,
  style,
  isDraggingItems,
  onFocus,
  onNavigate,
  onSelect,
  onContextMenu,
  onStartItemDrag,
  onDropIntoDir,
  onRestoreTrash,
  onPurgeTrash,
  onEmptyTrash,
}) => {
  const scrollRef = useRef<HTMLDivElement>(null);
  const lastClickedIdx = useRef<number>(-1);
  const [dropHoverDir, setDropHoverDir] = useState<string | null>(null);
  const [nativeIcons, setNativeIcons] = useState<Record<string, string>>({});
  const [rubberband, setRubberband] = useState<{
    x: number;
    y: number;
    w: number;
    h: number;
  } | null>(null);

  // Batch-load native Windows app icons for .exe, .lnk, .msi, .ico in this folder
  useEffect(() => {
    const iconTargets = entries
      .filter((e) => !e.is_dir && ["exe", "lnk", "msi", "ico"].includes(e.extension.toLowerCase()))
      .map((e) => e.path);
    if (iconTargets.length === 0) return;
    let cancelled = false;
    invoke<Record<string, string>>("get_file_icons", { paths: iconTargets })
      .then((map) => {
        if (!cancelled && map) {
          setNativeIcons((prev) => ({ ...prev, ...map }));
        }
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [entries]);

  const filtered = search.trim()
    ? entries.filter((e) => e.name.toLowerCase().includes(search.toLowerCase()))
    : entries;

  const taggedPaths = path.startsWith("tag:")
    ? Object.entries(tagStore.assignments)
        .filter(([, ids]) => ids.includes(path.slice(4)))
        .map(([p]) => p)
    : [];

  const handleItemClick = (
    e: React.MouseEvent,
    entry: FileEntry,
    idx: number
  ) => {
    e.stopPropagation();
    onFocus();
    if (e.shiftKey && lastClickedIdx.current >= 0) {
      const start = Math.min(lastClickedIdx.current, idx);
      const end = Math.max(lastClickedIdx.current, idx);
      const rangePaths = filtered.slice(start, end + 1).map((x) => x.path);
      onSelect(rangePaths);
    } else if (e.ctrlKey || e.metaKey) {
      lastClickedIdx.current = idx;
      onSelect(
        selected.includes(entry.path)
          ? selected.filter((x) => x !== entry.path)
          : [...selected, entry.path]
      );
    } else {
      lastClickedIdx.current = idx;
      onSelect([entry.path]);
    }
  };

  // Pointer drag-start on an item (threshold 6px so normal clicks & double-clicks work cleanly)
  const handleItemMouseDown = (e: React.MouseEvent, entry: FileEntry) => {
    if (e.button !== 0) return;
    e.stopPropagation();
    const startX = e.clientX;
    const startY = e.clientY;
    const dragPaths = selected.includes(entry.path) ? selected : [entry.path];

    const onMove = (ev: MouseEvent) => {
      if (Math.hypot(ev.clientX - startX, ev.clientY - startY) >= 6) {
        window.removeEventListener("mousemove", onMove);
        window.removeEventListener("mouseup", onUp);
        onStartItemDrag(dragPaths, ev.clientX, ev.clientY);
      }
    };
    const onUp = () => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
    };
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
  };

  // Rubber-band marquee selection & left-click empty space to deselect
  const handleBackgroundMouseDown = (e: React.MouseEvent) => {
    onFocus();
    // ONLY left-click clears selection or starts rubberband (never right-click!)
    if (e.button !== 0) return;
    if (!path || path.startsWith("tag:")) return;

    const startX = e.clientX;
    const startY = e.clientY;
    let dragged = false;

    const onMove = (ev: MouseEvent) => {
      const dx = ev.clientX - startX;
      const dy = ev.clientY - startY;
      if (!dragged && Math.hypot(dx, dy) < 5) return;
      dragged = true;

      const x = Math.min(startX, ev.clientX);
      const y = Math.min(startY, ev.clientY);
      const w = Math.abs(dx);
      const h = Math.abs(dy);
      setRubberband({ x, y, w, h });

      // Intersect with all rendered [data-entry-path] elements in this pane
      if (scrollRef.current) {
        const hits: string[] = [];
        const nodes = scrollRef.current.querySelectorAll<HTMLElement>("[data-entry-path]");
        nodes.forEach((el) => {
          const r = el.getBoundingClientRect();
          const intersects = !(r.right < x || r.left > x + w || r.bottom < y || r.top > y + h);
          if (intersects) {
            const p = el.getAttribute("data-entry-path");
            if (p) hits.push(p);
          }
        });
        onSelect(hits);
      }
    };

    const onUp = () => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
      setRubberband(null);
      if (!dragged) {
        onSelect([]);
      }
    };

    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
  };

  return (
    <div
      className={`pane-box ${isMultiPane && focused ? "focused-multi" : ""} ${
        isDraggingItems && dropHoverDir === path && path && !path.startsWith("tag:")
          ? "drop-target-active"
          : ""
      }`}
      style={style}
      onMouseDown={handleBackgroundMouseDown}
      onMouseEnter={() => {
        if (isDraggingItems && path && !path.startsWith("tag:")) setDropHoverDir(path);
      }}
      onMouseLeave={() => {
        if (dropHoverDir === path) setDropHoverDir(null);
      }}
      onMouseUp={() => {
        if (isDraggingItems && path && !path.startsWith("tag:")) {
          setDropHoverDir(null);
          onDropIntoDir(path);
        }
      }}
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

      <div className="pane-scroll" ref={scrollRef}>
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
        ) : path === "trash:" ? (
          <div>
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", marginBottom: 14 }}>
              <h3 style={{ display: "flex", alignItems: "center", gap: 8 }}>
                <Trash2 size={17} color="#9ca3af" /> Recycle Bin ({trashEntries.length})
              </h3>
              <div style={{ display: "flex", gap: 8 }}>
                {selected.length > 0 && (
                  <>
                    <button
                      className="btn btn-primary"
                      style={{ display: "inline-flex", alignItems: "center", gap: 6, padding: "5px 12px", fontSize: 12 }}
                      onClick={() => onRestoreTrash(selected)}
                    >
                      <RotateCcw size={13} /> Restore Selected ({selected.length})
                    </button>
                    <button
                      className="btn"
                      style={{ padding: "5px 12px", fontSize: 12, color: "#f87171" }}
                      onClick={() => onPurgeTrash(selected)}
                    >
                      Delete Permanently
                    </button>
                  </>
                )}
                {trashEntries.length > 0 && (
                  <button
                    className="btn"
                    style={{ padding: "5px 12px", fontSize: 12, color: "#f87171" }}
                    onClick={onEmptyTrash}
                  >
                    Empty Recycle Bin
                  </button>
                )}
              </div>
            </div>

            {trashEntries.length === 0 ? (
              <div style={{ color: "var(--text-muted)", padding: "32px 0", textAlign: "center" }}>
                Recycle Bin is empty.
              </div>
            ) : (
              <table className="file-table">
                <thead>
                  <tr>
                    <th>Name</th>
                    <th>Original Location</th>
                    <th style={{ width: 160 }}>Date Deleted</th>
                    <th style={{ width: 130 }}>Actions</th>
                  </tr>
                </thead>
                <tbody>
                  {trashEntries.map((item) => {
                    const isSel = selected.includes(item.id);
                    return (
                      <tr
                        key={item.id}
                        className={`file-row ${isSel ? "selected" : ""}`}
                        onClick={(e) => {
                          e.stopPropagation();
                          onFocus();
                          if (e.ctrlKey || e.metaKey) {
                            onSelect(
                              selected.includes(item.id)
                                ? selected.filter((x) => x !== item.id)
                                : [...selected, item.id]
                            );
                          } else {
                            onSelect([item.id]);
                          }
                        }}
                      >
                        <td style={{ display: "flex", alignItems: "center", gap: 8, height: "var(--row-height)" }}>
                          <File size={15} color="#cbd5e1" fill="#47556955" />
                          <span>{item.name}</span>
                        </td>
                        <td style={{ color: "var(--text-secondary)", fontSize: 12 }}>
                          {item.original_parent}
                        </td>
                        <td style={{ color: "var(--text-secondary)", fontSize: 12 }}>
                          {formatDate(item.deleted_ms)}
                        </td>
                        <td>
                          <div style={{ display: "flex", gap: 6 }}>
                            <button
                              className="btn"
                              style={{ padding: "2px 8px", fontSize: 11.5 }}
                              onClick={(e) => {
                                e.stopPropagation();
                                onRestoreTrash([item.id]);
                              }}
                            >
                              Restore
                            </button>
                            <button
                              className="btn"
                              style={{ padding: "2px 8px", fontSize: 11.5, color: "#f87171" }}
                              onClick={(e) => {
                                e.stopPropagation();
                                onPurgeTrash([item.id]);
                              }}
                            >
                              Purge
                            </button>
                          </div>
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            )}
          </div>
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
              {filtered.map((entry, idx) => {
                const isSel = selected.includes(entry.path);
                const entryTagIds = tagStore.assignments[entry.path] || [];
                const fileType = entry.is_dir
                  ? "File folder"
                  : entry.extension
                  ? `${entry.extension.toUpperCase()} File`
                  : "File";
                const isDropTarget = isDraggingItems && entry.is_dir && dropHoverDir === entry.path;
                return (
                  <tr
                    key={entry.path}
                    data-entry-path={entry.path}
                    className={`file-row ${isSel ? "selected" : ""} ${isDropTarget ? "drop-target-active" : ""}`}
                    onMouseDown={(e) => handleItemMouseDown(e, entry)}
                    onClick={(e) => handleItemClick(e, entry, idx)}
                    onMouseEnter={() => {
                      if (isDraggingItems && entry.is_dir) setDropHoverDir(entry.path);
                    }}
                    onMouseLeave={() => {
                      if (dropHoverDir === entry.path) setDropHoverDir(null);
                    }}
                    onMouseUp={(e) => {
                      if (isDraggingItems && entry.is_dir) {
                        e.stopPropagation();
                        setDropHoverDir(null);
                        onDropIntoDir(entry.path);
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
                      <FileIcon
                        isDir={entry.is_dir}
                        extension={entry.extension}
                        size={17}
                        nativeIconUrl={nativeIcons[entry.path]}
                      />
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
            {filtered.map((entry, idx) => {
              const isSel = selected.includes(entry.path);
              const isDropTarget = isDraggingItems && entry.is_dir && dropHoverDir === entry.path;
              return (
                <div
                  key={entry.path}
                  data-entry-path={entry.path}
                  className={`grid-card ${isSel ? "selected" : ""} ${isDropTarget ? "drop-target-active" : ""}`}
                  onMouseDown={(e) => handleItemMouseDown(e, entry)}
                  onClick={(e) => handleItemClick(e, entry, idx)}
                  onMouseEnter={() => {
                    if (isDraggingItems && entry.is_dir) setDropHoverDir(entry.path);
                  }}
                  onMouseLeave={() => {
                    if (dropHoverDir === entry.path) setDropHoverDir(null);
                  }}
                  onMouseUp={(e) => {
                    if (isDraggingItems && entry.is_dir) {
                      e.stopPropagation();
                      setDropHoverDir(null);
                      onDropIntoDir(entry.path);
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
                  <FileIcon
                    isDir={entry.is_dir}
                    extension={entry.extension}
                    size={36}
                    nativeIconUrl={nativeIcons[entry.path]}
                  />
                  <span className="grid-card-name">{entry.name}</span>
                </div>
              );
            })}
          </div>
        )}
      </div>

      {rubberband && (
        <div
          className="rubberband-box"
          style={{
            left: rubberband.x,
            top: rubberband.y,
            width: rubberband.w,
            height: rubberband.h,
          }}
        />
      )}
    </div>
  );
};
