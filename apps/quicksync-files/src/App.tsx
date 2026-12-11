import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import {
  ArrowLeft,
  ArrowRight,
  ArrowUp,
  ChevronRight,
  Columns2,
  Download,
  File,
  FileText,
  Film,
  Folder,
  FolderPlus,
  Grid2x2,
  HardDrive,
  Home,
  Image as ImageIcon,
  LayoutGrid,
  List,
  Loader2,
  Minus,
  Monitor,
  Music,
  Plus,
  RefreshCw,
  Rows2,
  Search,
  Settings,
  Square,
  Trash2,
  X,
  Zap,
} from "lucide-react";
import {
  AppSettings,
  DriveInfo,
  FileEntry,
  QuickAccessItem,
  TagStore,
  TrashEntry,
  TransferJob,
  ViewMode,
} from "./types";
import { FilePane } from "./components/FilePane";
import { ContextMenu } from "./components/ContextMenu";
import { FolderPickerModal } from "./components/FolderPickerModal";
import { TransferPanel } from "./components/TransferPanel";
import { SettingsModal } from "./components/SettingsModal";
import { DialogConfig, FluentDialog } from "./components/FluentDialog";

type SplitLayout = "single" | "horizontal" | "vertical" | "quad";

interface PaneState {
  path: string;
  history: string[];
  historyIndex: number;
  entries: FileEntry[];
  selected: string[];
}

interface TabState {
  id: number;
  layout: SplitLayout;
  panes: PaneState[];
  activePane: number;
  splitX: number; // percentage 15..85
  splitY: number; // percentage 15..85
}

interface ClipboardState {
  mode: "copy" | "cut";
  paths: string[];
}

const DEFAULT_SETTINGS: AppSettings = {
  theme: "system",
  accent: "#0078d4",
  density: "comfortable",
  showHidden: false,
  threads: 0, // 0 = auto-set to system max
  verifyMoves: true,
};

function makePane(path = ""): PaneState {
  return { path, history: [path], historyIndex: 0, entries: [], selected: [] };
}

function makeTab(id: number, path = ""): TabState {
  return {
    id,
    layout: "single",
    panes: [makePane(path), makePane(""), makePane(""), makePane("")],
    activePane: 0,
    splitX: 50,
    splitY: 50,
  };
}

function loadSettings(): AppSettings {
  try {
    const raw = localStorage.getItem("quicksync_settings");
    if (raw) return { ...DEFAULT_SETTINGS, ...JSON.parse(raw) };
  } catch {
    // ignore
  }
  return DEFAULT_SETTINGS;
}

function loadCached<T>(key: string, fallback: T): T {
  try {
    const raw = localStorage.getItem(key);
    if (raw) return JSON.parse(raw);
  } catch {
    // ignore
  }
  return fallback;
}

export default function App() {
  const [settings, setSettings] = useState<AppSettings>(loadSettings);
  const [systemThreads, setSystemThreads] = useState<number>(navigator.hardwareConcurrency || 8);
  const [drives, setDrives] = useState<DriveInfo[]>(() => loadCached("quicksync_drives", []));
  const [quickAccess, setQuickAccess] = useState<QuickAccessItem[]>(() =>
    loadCached("quicksync_qa", [])
  );
  const [pinnedItems, setPinnedItems] = useState<QuickAccessItem[]>(() =>
    loadCached("quicksync_pinned", [])
  );
  const [tagStore, setTagStore] = useState<TagStore>(() =>
    loadCached("quicksync_tags", { tags: [], assignments: {} })
  );
  const [trashEntries, setTrashEntries] = useState<TrashEntry[]>([]);

  const togglePinItem = (entry: FileEntry) => {
    setPinnedItems((prev) => {
      const exists = prev.some((p) => p.path === entry.path);
      const next = exists
        ? prev.filter((p) => p.path !== entry.path)
        : [
            ...prev,
            {
              id: entry.is_dir ? "pin-folder" : "pin-file",
              label: entry.name,
              path: entry.path,
              icon: entry.is_dir ? "pin-folder" : "pin-file",
            },
          ];
      localStorage.setItem("quicksync_pinned", JSON.stringify(next));
      return next;
    });
  };

  const [tabs, setTabs] = useState<TabState[]>([makeTab(1, "")]);
  const [activeTabId, setActiveTabId] = useState<number>(1);
  const [search, setSearch] = useState<string>("");
  const [viewMode, setViewMode] = useState<ViewMode>("details");
  const [editingPath, setEditingPath] = useState<boolean>(false);
  const [pathInput, setPathInput] = useState<string>("");

  const [clipboard, setClipboard] = useState<ClipboardState | null>(null);
  const [jobs, setJobs] = useState<TransferJob[]>([]);
  const [transfersOpen, setTransfersOpen] = useState<boolean>(false);
  const [settingsOpen, setSettingsOpen] = useState<boolean>(false);
  const [sidebarWidth, setSidebarWidth] = useState<number>(224);

  const [contextMenu, setContextMenu] = useState<{
    x: number;
    y: number;
    target: FileEntry | null;
  } | null>(null);

  const [pickerState, setPickerState] = useState<{
    mode: "move" | "copy";
    sources: string[];
  } | null>(null);
  const [dialog, setDialog] = useState<DialogConfig | null>(null);
  const [dragState, setDragState] = useState<{
    paths: string[];
    x: number;
    y: number;
  } | null>(null);

  const stageRef = useRef<HTMLDivElement>(null);

  const activeTab = useMemo(
    () => tabs.find((t) => t.id === activeTabId) || tabs[0],
    [tabs, activeTabId]
  );
  const activePane = activeTab.panes[activeTab.activePane] || activeTab.panes[0];

  const updateActiveTab = useCallback(
    (updater: (t: TabState) => TabState) => {
      setTabs((prev) => prev.map((t) => (t.id === activeTab.id ? updater(t) : t)));
    },
    [activeTab.id]
  );

  // Apply theme, accent, and density
  useEffect(() => {
    localStorage.setItem("quicksync_settings", JSON.stringify(settings));
    const resolvedTheme =
      settings.theme === "system"
        ? window.matchMedia("(prefers-color-scheme: dark)").matches
          ? "dark"
          : "light"
        : settings.theme;
    document.documentElement.setAttribute("data-theme", resolvedTheme);
    document.documentElement.setAttribute("data-density", settings.density);
    document.documentElement.setAttribute(
      "data-platform",
      navigator.userAgent.toLowerCase().includes("linux") ? "linux" : "windows"
    );
    document.documentElement.style.setProperty("--accent", settings.accent);
  }, [settings]);

  const refreshSystem = useCallback(async () => {
    const [d, qa, ts] = await Promise.all([
      invoke<DriveInfo[]>("list_drives"),
      invoke<QuickAccessItem[]>("get_quick_access"),
      invoke<TagStore>("get_tag_store"),
    ]);
    setDrives(d);
    setQuickAccess(qa);
    setTagStore(ts);
    try {
      localStorage.setItem("quicksync_drives", JSON.stringify(d));
      localStorage.setItem("quicksync_qa", JSON.stringify(qa));
      localStorage.setItem("quicksync_tags", JSON.stringify(ts));
    } catch {
      // ignore
    }
  }, []);

  const refreshTrash = useCallback(async () => {
    try {
      const list = await invoke<TrashEntry[]>("list_trash");
      setTrashEntries(list);
    } catch {
      setTrashEntries([]);
    }
  }, []);

  const loadPaneDir = useCallback(
    async (tabId: number, paneIdx: number, path: string) => {
      if (path === "trash:") {
        refreshTrash();
        return;
      }
      if (!path || path.startsWith("tag:")) {
        setTabs((prev) =>
          prev.map((t) => {
            if (t.id !== tabId) return t;
            const panes = [...t.panes];
            panes[paneIdx] = { ...panes[paneIdx], entries: [] };
            return { ...t, panes };
          })
        );
        return;
      }
      try {
        const list = await invoke<FileEntry[]>("list_directory", {
          path,
          showHidden: settings.showHidden,
        });
        setTabs((prev) =>
          prev.map((t) => {
            if (t.id !== tabId) return t;
            const panes = [...t.panes];
            panes[paneIdx] = { ...panes[paneIdx], entries: list };
            return { ...t, panes };
          })
        );
      } catch {
        // ignore unreadable
      }
    },
    [settings.showHidden]
  );

  const navigatePane = useCallback(
    (paneIdx: number, nextPath: string) => {
      updateActiveTab((t) => {
        const panes = [...t.panes];
        const p = panes[paneIdx];
        const nextHist = [...p.history.slice(0, p.historyIndex + 1), nextPath];
        panes[paneIdx] = {
          ...p,
          path: nextPath,
          history: nextHist,
          historyIndex: nextHist.length - 1,
          selected: [],
        };
        return { ...t, panes, activePane: paneIdx };
      });
      loadPaneDir(activeTab.id, paneIdx, nextPath);
    },
    [activeTab.id, loadPaneDir, updateActiveTab]
  );

  useEffect(() => {
    // Reveal window on first painted frame (zero blank flash!)
    requestAnimationFrame(() => {
      const win = getCurrentWindow();
      win.show().catch(() => {});
      win.setFocus().catch(() => {});
    });

    refreshSystem();
    invoke<number>("get_system_threads")
      .then((maxThreads) => {
        setSystemThreads(maxThreads);
        setSettings((prev) => {
          // Auto-set to system max if unset or previously defaulted to old hardcoded 12
          if (!prev.threads || prev.threads === 12) {
            return { ...prev, threads: maxThreads };
          }
          return prev;
        });
      })
      .catch(() => {});
    invoke<string | null>("get_startup_path")
      .then((p) => {
        if (p) navigatePane(0, p);
      })
      .catch(() => {});
  }, []);

  useEffect(() => {
    setPathInput(activePane.path);
  }, [activePane.path]);

  // Listen to live Quick Sync transfer progress events
  useEffect(() => {
    const unlisten = listen<TransferJob>("transfer-progress", (ev) => {
      const job = ev.payload;
      setJobs((prev) => {
        const idx = prev.findIndex((j) => j.job_id === job.job_id);
        if (idx >= 0) {
          const copy = [...prev];
          copy[idx] = job;
          return copy;
        }
        return [job, ...prev];
      });
      if (job.done) {
        activeTab.panes.forEach((p, idx) => {
          if (p.path) loadPaneDir(activeTab.id, idx, p.path);
        });
        if (job.operation === "trash" || job.operation === "restore" || job.operation === "delete") {
          refreshTrash();
        }
        refreshSystem();
      }
    });
    return () => {
      unlisten.then((fn) => fn());
    };
  }, [activeTab, loadPaneDir, refreshSystem]);

  const goBack = () => {
    if (activePane.historyIndex <= 0) return;
    const nextIdx = activePane.historyIndex - 1;
    const nextPath = activePane.history[nextIdx];
    updateActiveTab((t) => {
      const panes = [...t.panes];
      panes[t.activePane] = { ...panes[t.activePane], historyIndex: nextIdx, path: nextPath, selected: [] };
      return { ...t, panes };
    });
    loadPaneDir(activeTab.id, activeTab.activePane, nextPath);
  };

  const goForward = () => {
    if (activePane.historyIndex >= activePane.history.length - 1) return;
    const nextIdx = activePane.historyIndex + 1;
    const nextPath = activePane.history[nextIdx];
    updateActiveTab((t) => {
      const panes = [...t.panes];
      panes[t.activePane] = { ...panes[t.activePane], historyIndex: nextIdx, path: nextPath, selected: [] };
      return { ...t, panes };
    });
    loadPaneDir(activeTab.id, activeTab.activePane, nextPath);
  };

  const goUp = () => {
    if (!activePane.path || activePane.path.startsWith("tag:")) {
      navigatePane(activeTab.activePane, "");
      return;
    }
    const clean = activePane.path.replace(/[\\/]+$/, "");
    const idx = Math.max(clean.lastIndexOf("\\"), clean.lastIndexOf("/"));
    if (idx <= 0) {
      navigatePane(activeTab.activePane, "");
    } else {
      let parent = clean.slice(0, idx);
      if (parent.endsWith(":")) parent += "\\";
      navigatePane(activeTab.activePane, parent);
    }
  };

  const startQuickSyncTransfer = async (
    sources: string[],
    dest: string,
    isMove: boolean,
    verify = isMove ? settings.verifyMoves : false,
    exclude: string[] = []
  ) => {
    if (!sources.length || !dest) return;
    await invoke("start_transfer", {
      sources,
      dest,
      isMove,
      verify,
      threads: settings.threads,
      exclude,
    });
  };

  const handlePaste = async () => {
    if (!clipboard || !activePane.path || activePane.path.startsWith("tag:")) return;
    await startQuickSyncTransfer(clipboard.paths, activePane.path, clipboard.mode === "cut");
    if (clipboard.mode === "cut") setClipboard(null);
  };

  // Handle external OS drag-and-drop into Quick Sync Files via Tauri native event (zero permission popup!)
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    getCurrentWebview()
      .onDragDropEvent((event) => {
        if (event.payload.type === "drop") {
          const dropped = event.payload.paths;
          if (dropped.length > 0 && activePane.path && !activePane.path.startsWith("tag:")) {
            startQuickSyncTransfer(dropped, activePane.path, false);
          }
        }
      })
      .then((fn) => {
        unlisten = fn;
      })
      .catch(() => {});
    return () => {
      if (unlisten) unlisten();
    };
  }, [activePane.path, settings.threads]);

  // Track pointer during in-app drag-and-drop
  useEffect(() => {
    if (!dragState) return;
    const onMove = (e: MouseEvent) => {
      setDragState((prev) => (prev ? { ...prev, x: e.clientX, y: e.clientY } : null));
    };
    const onUp = () => setDragState(null);
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
    return () => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
    };
  }, [!!dragState]);

  // Move directly to Recycle Bin with live progress indicator (no confirmation popup!)
  const handleDelete = async (paths: string[]) => {
    if (!paths.length) return;
    await invoke("start_delete", { paths });
  };

  const handleCompress = async (paths: string[]) => {
    if (!paths.length || !activePane.path || activePane.path.startsWith("tag:")) return;
    const first = paths[0];
    const baseName = first.split(/[\\/]/).pop()?.replace(/\.[^.]+$/, "") || "archive";
    const sep = activePane.path.includes("\\") ? "\\" : "/";
    const destZip = `${activePane.path.replace(/[\\/]+$/, "")}${sep}${baseName}.zip`;
    await invoke("start_compress", { sources: paths, destZip });
  };

  const handleExtract = async (archivePath: string, intoSubfolder: boolean) => {
    if (!activePane.path || activePane.path.startsWith("tag:")) return;
    const sep = activePane.path.includes("\\") ? "\\" : "/";
    const baseDir = activePane.path.replace(/[\\/]+$/, "");
    let destDir = baseDir;
    if (intoSubfolder) {
      const folderName = archivePath.split(/[\\/]/).pop()?.replace(/\.[^.]+$/, "") || "extracted";
      destDir = `${baseDir}${sep}${folderName}`;
    }
    await invoke("start_extract", { archivePath, destDir });
  };

  const handleRestoreTrash = async (ids: string[]) => {
    if (!ids.length) return;
    await invoke("start_restore_trash", { ids });
  };

  const handlePurgeTrash = (ids: string[]) => {
    if (!ids.length) return;
    setDialog({
      type: "confirm",
      title: "Delete Permanently",
      message: `Permanently delete ${ids.length} item${ids.length > 1 ? "s" : ""} from the Recycle Bin? This cannot be undone.`,
      confirmLabel: "Delete Permanently",
      danger: true,
      onConfirm: async () => {
        await invoke("start_purge_trash", { ids });
      },
    });
  };

  const handleEmptyTrash = () => {
    setDialog({
      type: "confirm",
      title: "Empty Recycle Bin",
      message: "Permanently delete all items in the Recycle Bin? This cannot be undone.",
      confirmLabel: "Empty Recycle Bin",
      danger: true,
      onConfirm: async () => {
        await invoke("start_empty_trash");
      },
    });
  };

  const handleRename = (entry: FileEntry) => {
    setDialog({
      type: "prompt",
      title: "Rename",
      defaultValue: entry.name,
      confirmLabel: "Rename",
      onConfirm: async (next) => {
        if (!next || next === entry.name) return;
        await invoke("rename_item", { path: entry.path, newName: next });
        loadPaneDir(activeTab.id, activeTab.activePane, activePane.path);
      },
    });
  };

  const handleNewFolder = () => {
    if (!activePane.path || activePane.path.startsWith("tag:")) return;
    setDialog({
      type: "prompt",
      title: "New Folder",
      defaultValue: "New Folder",
      confirmLabel: "Create",
      onConfirm: async (name) => {
        if (!name) return;
        await invoke("create_folder", { parent: activePane.path, name });
        loadPaneDir(activeTab.id, activeTab.activePane, activePane.path);
      },
    });
  };

  const handleNewFile = () => {
    if (!activePane.path || activePane.path.startsWith("tag:")) return;
    setDialog({
      type: "prompt",
      title: "New Text File",
      defaultValue: "New Text Document.txt",
      confirmLabel: "Create",
      onConfirm: async (name) => {
        if (!name) return;
        await invoke("create_file", { parent: activePane.path, name });
        loadPaneDir(activeTab.id, activeTab.activePane, activePane.path);
      },
    });
  };

  // Smooth drag-to-resize for Horizontal, Vertical, and Center Cross splitters
  const startDrag = (axis: "x" | "y" | "both") => (e: React.MouseEvent) => {
    e.preventDefault();
    const onMove = (ev: MouseEvent) => {
      const rect = stageRef.current?.getBoundingClientRect();
      if (!rect) return;
      updateActiveTab((t) => {
        let nextX = t.splitX;
        let nextY = t.splitY;
        if (axis === "x" || axis === "both") {
          nextX = Math.max(18, Math.min(82, ((ev.clientX - rect.left) / rect.width) * 100));
        }
        if (axis === "y" || axis === "both") {
          nextY = Math.max(18, Math.min(82, ((ev.clientY - rect.top) / rect.height) * 100));
        }
        return { ...t, splitX: nextX, splitY: nextY };
      });
    };
    const onUp = () => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
    };
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
  };

  const startSidebarDrag = (e: React.MouseEvent) => {
    e.preventDefault();
    const startX = e.clientX;
    const startW = sidebarWidth;
    const onMove = (ev: MouseEvent) => {
      setSidebarWidth(Math.max(160, Math.min(420, startW + (ev.clientX - startX))));
    };
    const onUp = () => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
    };
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
  };

  // Global keyboard shortcuts
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.target as HTMLElement)?.tagName === "INPUT") return;
      if (e.ctrlKey && e.key.toLowerCase() === "c" && activePane.selected.length) {
        setClipboard({ mode: "copy", paths: activePane.selected });
      } else if (e.ctrlKey && e.key.toLowerCase() === "x" && activePane.selected.length) {
        setClipboard({ mode: "cut", paths: activePane.selected });
      } else if (e.ctrlKey && e.key.toLowerCase() === "v" && clipboard) {
        handlePaste();
      } else if (e.key === "Delete" && activePane.selected.length) {
        handleDelete(activePane.selected);
      } else if (e.key === "Backspace") {
        goUp();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [activePane, clipboard]);

  const activeJobCount = jobs.filter((j) => !j.done).length;

  const getTabTitle = (t: TabState) => {
    const p = t.panes[t.activePane]?.path || "";
    if (!p) return "Home";
    if (p === "trash:") return "Recycle Bin";
    if (p.startsWith("tag:")) {
      const def = tagStore.tags.find((x) => x.id === p.slice(4));
      return `Tag: ${def ? def.name : p.slice(4)}`;
    }
    const clean = p.replace(/[\\/]+$/, "");
    const parts = clean.split(/[\\/]/);
    return parts[parts.length - 1] || p;
  };

  // Compute CSS positioning for 1, 2 (H/V), or 4 (Quad/Cross) panes inside the single tab
  const visiblePanes: { idx: number; style: React.CSSProperties }[] = useMemo(() => {
    const { layout, splitX, splitY } = activeTab;
    const gap = 4;
    if (layout === "single") {
      return [{ idx: 0, style: { inset: 0 } }];
    }
    if (layout === "horizontal") {
      return [
        { idx: 0, style: { top: 0, bottom: 0, left: 0, width: `calc(${splitX}% - ${gap}px)` } },
        { idx: 1, style: { top: 0, bottom: 0, left: `calc(${splitX}% + ${gap}px)`, right: 0 } },
      ];
    }
    if (layout === "vertical") {
      return [
        { idx: 0, style: { left: 0, right: 0, top: 0, height: `calc(${splitY}% - ${gap}px)` } },
        { idx: 1, style: { left: 0, right: 0, top: `calc(${splitY}% + ${gap}px)`, bottom: 0 } },
      ];
    }
    // quad / cross split
    return [
      { idx: 0, style: { top: 0, left: 0, width: `calc(${splitX}% - ${gap}px)`, height: `calc(${splitY}% - ${gap}px)` } },
      { idx: 1, style: { top: 0, left: `calc(${splitX}% + ${gap}px)`, right: 0, height: `calc(${splitY}% - ${gap}px)` } },
      { idx: 2, style: { top: `calc(${splitY}% + ${gap}px)`, bottom: 0, left: 0, width: `calc(${splitX}% - ${gap}px)` } },
      { idx: 3, style: { top: `calc(${splitY}% + ${gap}px)`, bottom: 0, left: `calc(${splitX}% + ${gap}px)`, right: 0 } },
    ];
  }, [activeTab]);

  return (
    <div
      className="app-shell"
      onClick={() => setContextMenu(null)}
      onContextMenu={(e) => e.preventDefault()}
    >
      {/* Frameless Windows 11 / Chrome Flared-Corner Tab Bar */}
      <div className="tab-bar" data-tauri-drag-region>
        {tabs.map((t) => (
          <div
            key={t.id}
            className={`tab-item ${t.id === activeTab.id ? "active" : ""}`}
            onClick={() => setActiveTabId(t.id)}
          >
            {t.panes[t.activePane]?.path ? (
              <Folder size={14} color="#eab308" />
            ) : (
              <Home size={14} color="var(--accent)" />
            )}
            <span className="tab-title">{getTabTitle(t)}</span>
            {tabs.length > 1 && (
              <X
                size={13}
                onClick={(e) => {
                  e.stopPropagation();
                  const next = tabs.filter((x) => x.id !== t.id);
                  setTabs(next);
                  if (activeTabId === t.id) setActiveTabId(next[0].id);
                }}
              />
            )}
          </div>
        ))}
        <button
          className="icon-btn"
          style={{ marginBottom: 3, marginLeft: 4 }}
          title="New Tab"
          onClick={() => {
            const id = Date.now();
            setTabs((prev) => [...prev, makeTab(id, "")]);
            setActiveTabId(id);
          }}
        >
          <Plus size={15} />
        </button>

        <div className="titlebar-spacer" data-tauri-drag-region />

        <div className="window-controls">
          <button className="win-btn" title="Minimize" onClick={() => getCurrentWindow().minimize()}>
            <Minus size={14} />
          </button>
          <button
            className="win-btn"
            title="Maximize / Restore"
            onClick={() => getCurrentWindow().toggleMaximize()}
          >
            <Square size={11} />
          </button>
          <button className="win-btn close" title="Close" onClick={() => getCurrentWindow().close()}>
            <X size={15} />
          </button>
        </div>
      </div>

      {/* Seamless Toolbar */}
      <div className="toolbar">
        <button className="icon-btn" onClick={goBack} title="Back">
          <ArrowLeft size={16} />
        </button>
        <button className="icon-btn" onClick={goForward} title="Forward">
          <ArrowRight size={16} />
        </button>
        <button className="icon-btn" onClick={goUp} title="Up">
          <ArrowUp size={16} />
        </button>
        <button
          className="icon-btn"
          onClick={() => {
            loadPaneDir(activeTab.id, activeTab.activePane, activePane.path);
            refreshSystem();
          }}
          title="Refresh"
        >
          <RefreshCw size={15} />
        </button>

        {/* Interactive Breadcrumb Address Bar */}
        <div
          className="address-bar"
          onClick={() => {
            setEditingPath(true);
            setPathInput(activePane.path);
          }}
        >
          {editingPath ? (
            <input
              autoFocus
              value={pathInput}
              onChange={(e) => setPathInput(e.target.value)}
              onBlur={() => setEditingPath(false)}
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  setEditingPath(false);
                  navigatePane(activeTab.activePane, pathInput.trim());
                } else if (e.key === "Escape") {
                  setEditingPath(false);
                }
              }}
            />
          ) : !activePane.path ? (
            <span style={{ fontSize: 12.5, display: "flex", alignItems: "center", gap: 6 }}>
              <Home size={13} color="var(--accent)" /> Home
            </span>
          ) : activePane.path === "trash:" ? (
            <span style={{ fontSize: 12.5, display: "flex", alignItems: "center", gap: 6 }}>
              <Trash2 size={13} color="#9ca3af" /> Recycle Bin
            </span>
          ) : activePane.path.startsWith("tag:") ? (
            <span style={{ fontSize: 12.5 }}>Tag: {activePane.path.slice(4)}</span>
          ) : (
            <div style={{ display: "flex", alignItems: "center", overflow: "hidden" }}>
              {activePane.path
                .replace(/[\\/]+$/, "")
                .split(/[\\/]/)
                .filter(Boolean)
                .map((seg, idx, arr) => {
                  const sep = activePane.path.includes("\\") ? "\\" : "/";
                  const target =
                    idx === 0 && seg.endsWith(":")
                      ? `${seg}\\`
                      : (activePane.path.startsWith("/") ? "/" : "") +
                        arr.slice(0, idx + 1).join(sep);
                  return (
                    <React.Fragment key={target}>
                      {idx > 0 && <ChevronRight size={12} className="crumb-sep" />}
                      <button
                        className="crumb-btn"
                        onClick={(e) => {
                          e.stopPropagation();
                          navigatePane(activeTab.activePane, target);
                        }}
                      >
                        {seg}
                      </button>
                    </React.Fragment>
                  );
                })}
            </div>
          )}
        </div>

        {/* Search */}
        <div className="search-box">
          <Search size={14} color="var(--text-muted)" />
          <input
            placeholder="Filter folder..."
            value={search}
            onChange={(e) => setSearch(e.target.value)}
          />
        </div>

        {/* Native Split-Pane Selector (Single | Side-by-Side | Top-Bottom | 2x2 Cross) */}
        <div className="split-group" title="Split Pane Layout">
          <button
            className={`icon-btn ${activeTab.layout === "single" ? "active" : ""}`}
            style={{ width: 26, height: 26 }}
            title="Single Pane"
            onClick={() => updateActiveTab((t) => ({ ...t, layout: "single", activePane: 0 }))}
          >
            <Square size={13} />
          </button>
          <button
            className={`icon-btn ${activeTab.layout === "horizontal" ? "active" : ""}`}
            style={{ width: 26, height: 26 }}
            title="Side-by-Side Split (Left | Right)"
            onClick={() => updateActiveTab((t) => ({ ...t, layout: "horizontal" }))}
          >
            <Columns2 size={14} />
          </button>
          <button
            className={`icon-btn ${activeTab.layout === "vertical" ? "active" : ""}`}
            style={{ width: 26, height: 26 }}
            title="Top / Bottom Split"
            onClick={() => updateActiveTab((t) => ({ ...t, layout: "vertical" }))}
          >
            <Rows2 size={14} />
          </button>
          <button
            className={`icon-btn ${activeTab.layout === "quad" ? "active" : ""}`}
            style={{ width: 26, height: 26 }}
            title="2×2 Cross Split"
            onClick={() => updateActiveTab((t) => ({ ...t, layout: "quad" }))}
          >
            <Grid2x2 size={14} />
          </button>
        </div>

        <button className="icon-btn" title="New Folder" onClick={handleNewFolder}>
          <FolderPlus size={16} />
        </button>
        <button
          className={`icon-btn ${viewMode === "details" ? "active" : ""}`}
          title="Details View"
          onClick={() => setViewMode("details")}
        >
          <List size={16} />
        </button>
        <button
          className={`icon-btn ${viewMode === "grid" ? "active" : ""}`}
          title="Grid View"
          onClick={() => setViewMode("grid")}
        >
          <LayoutGrid size={16} />
        </button>
        <button
          className={`icon-btn ${activeJobCount > 0 ? "active" : ""}`}
          title="Quick Sync Transfers & Power Tools"
          onClick={() => setTransfersOpen(true)}
        >
          {activeJobCount > 0 ? <Loader2 size={16} className="spin" /> : <Zap size={16} />}
        </button>
        <button className="icon-btn" title="Settings" onClick={() => setSettingsOpen(true)}>
          <Settings size={16} />
        </button>
      </div>

      {/* Seamless Workspace */}
      <div className="workspace">
        <aside className="sidebar" style={{ width: sidebarWidth }}>
          <div>
            <button
              className={`nav-item ${activePane.path === "" ? "active" : ""}`}
              onClick={() => navigatePane(activeTab.activePane, "")}
            >
              <Home size={15} color="var(--accent)" />
              <span>Home</span>
            </button>
          </div>

          <div>
            <div className="sidebar-section-title">Quick Access</div>
            {quickAccess.map((q) => {
              const icon =
                q.id === "desktop" ? (
                  <Monitor size={15} color="#38bdf8" fill="#38bdf828" />
                ) : q.id === "downloads" ? (
                  <Download size={15} color="#2dd4bf" />
                ) : q.id === "documents" ? (
                  <FileText size={15} color="#94a3b8" fill="#94a3b830" />
                ) : q.id === "pictures" ? (
                  <ImageIcon size={15} color="#60a5fa" fill="#60a5fa28" />
                ) : q.id === "videos" ? (
                  <Film size={15} color="#a78bfa" fill="#a78bfa28" />
                ) : q.id === "music" ? (
                  <Music size={15} color="#fb7185" fill="#fb718528" />
                ) : (
                  <Folder size={15} color="#f5c242" fill="#f5c242" />
                );
              return (
                <button
                  key={q.id}
                  className={`nav-item ${activePane.path === q.path ? "active" : ""}`}
                  onClick={() => navigatePane(activeTab.activePane, q.path)}
                  onContextMenu={(e) => {
                    e.preventDefault();
                    e.stopPropagation();
                    setContextMenu({
                      x: e.clientX,
                      y: e.clientY,
                      target: {
                        name: q.label,
                        path: q.path,
                        is_dir: true,
                        size: 0,
                        modified_ms: 0,
                        extension: "",
                        is_hidden: false,
                      },
                    });
                  }}
                >
                  {icon}
                  <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                    {q.label}
                  </span>
                </button>
              );
            })}
            <button
              className={`nav-item ${activePane.path === "trash:" ? "active" : ""}`}
              onClick={() => navigatePane(activeTab.activePane, "trash:")}
            >
              <Trash2 size={15} color="#9ca3af" />
              <span>Recycle Bin</span>
            </button>
          </div>

          <div>
            <div className="sidebar-section-title">Drives</div>
            {drives.map((d) => {
              const pct = d.total_bytes > 0 ? (d.used_bytes / d.total_bytes) * 100 : 0;
              return (
                <button
                  key={d.mount_point}
                  className={`nav-item ${activePane.path === d.mount_point ? "active" : ""}`}
                  style={{ flexDirection: "column", alignItems: "stretch", gap: 3 }}
                  onClick={() => navigatePane(activeTab.activePane, d.mount_point)}
                  onContextMenu={(e) => {
                    e.preventDefault();
                    e.stopPropagation();
                    setContextMenu({
                      x: e.clientX,
                      y: e.clientY,
                      target: {
                        name: d.name,
                        path: d.mount_point,
                        is_dir: true,
                        size: 0,
                        modified_ms: 0,
                        extension: "",
                        is_hidden: false,
                      },
                    });
                  }}
                >
                  <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                    <HardDrive size={14} />
                    <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                      {d.name}
                    </span>
                  </div>
                  <div className="drive-mini-bar">
                    <div className={`drive-mini-fill ${pct > 90 ? "warn" : ""}`} style={{ width: `${pct}%` }} />
                  </div>
                </button>
              );
            })}
            <button
              className={`nav-item ${activePane.path === "trash:" ? "active" : ""}`}
              onClick={() => navigatePane(activeTab.activePane, "trash:")}
            >
              <Trash2 size={15} color="#9ca3af" />
              <span>Recycle Bin</span>
            </button>
          </div>

          <div>
            <div className="sidebar-section-title">Tags</div>
            {tagStore.tags.map((t) => (
              <button
                key={t.id}
                className={`nav-item ${activePane.path === `tag:${t.id}` ? "active" : ""}`}
                onClick={() => navigatePane(activeTab.activePane, `tag:${t.id}`)}
              >
                <span className="tag-dot" style={{ background: t.color }} />
                <span>{t.name}</span>
              </button>
            ))}
          </div>
        </aside>

        <div
          className="sidebar-resizer"
          onMouseDown={startSidebarDrag}
          title="Drag to resize sidebar"
        />

        {/* Split-Pane Stage */}
        <div className="panes-stage" ref={stageRef}>
          {visiblePanes.map(({ idx, style }) => {
            const p = activeTab.panes[idx];
            return (
              <FilePane
                key={idx}
                paneIndex={idx}
                path={p.path}
                entries={p.entries}
                selected={p.selected}
                focused={activeTab.activePane === idx}
                isMultiPane={activeTab.layout !== "single"}
                viewMode={viewMode}
                search={search}
                drives={drives}
                quickAccess={quickAccess}
                pinnedItems={pinnedItems}
                tagStore={tagStore}
                trashEntries={trashEntries}
                style={style}
                isDraggingItems={!!dragState}
                onFocus={() => updateActiveTab((t) => ({ ...t, activePane: idx }))}
                onNavigate={(next) => navigatePane(idx, next)}
                onSelect={(paths) =>
                  updateActiveTab((t) => {
                    const panes = [...t.panes];
                    panes[idx] = { ...panes[idx], selected: paths };
                    return { ...t, panes, activePane: idx };
                  })
                }
                onContextMenu={(x, y, target) => setContextMenu({ x, y, target })}
                onStartItemDrag={(paths, x, y) => setDragState({ paths, x, y })}
                onDropIntoDir={(destDir) => {
                  if (!dragState) return;
                  const valid = dragState.paths.filter((p) => p !== destDir);
                  setDragState(null);
                  if (valid.length > 0) {
                    startQuickSyncTransfer(valid, destDir, true);
                  }
                }}
                onRestoreTrash={handleRestoreTrash}
                onPurgeTrash={handlePurgeTrash}
                onEmptyTrash={handleEmptyTrash}
              />
            );
          })}

          {/* Drag-to-resize split handles */}
          {(activeTab.layout === "horizontal" || activeTab.layout === "quad") && (
            <div
              className="splitter-v"
              style={{ left: `${activeTab.splitX}%` }}
              onMouseDown={startDrag("x")}
            />
          )}
          {(activeTab.layout === "vertical" || activeTab.layout === "quad") && (
            <div
              className="splitter-h"
              style={{ top: `${activeTab.splitY}%` }}
              onMouseDown={startDrag("y")}
            />
          )}
          {activeTab.layout === "quad" && (
            <div
              className="splitter-center"
              style={{ left: `${activeTab.splitX}%`, top: `${activeTab.splitY}%` }}
              onMouseDown={startDrag("both")}
              title="Drag to resize all 4 panes"
            />
          )}
        </div>
      </div>

      {/* Seamless Status Bar */}
      <div className="status-bar">
        <span>
          {activePane.path && !activePane.path.startsWith("tag:")
            ? `${activePane.entries.length} items${activePane.selected.length ? ` · ${activePane.selected.length} selected` : ""}`
            : `${drives.length} drives connected`}
        </span>
        <span>Quick Sync Engine Ready ({settings.threads} workers)</span>
      </div>

      {/* Context Menu */}
      {contextMenu && (
        <ContextMenu
          x={contextMenu.x}
          y={contextMenu.y}
          target={contextMenu.target}
          currentDir={activePane.path}
          hasClipboard={!!clipboard}
          isPinned={!!(contextMenu.target && pinnedItems.some((p) => p.path === contextMenu.target!.path))}
          tagStore={tagStore}
          onClose={() => setContextMenu(null)}
          onCopy={() => setClipboard({ mode: "copy", paths: activePane.selected })}
          onCut={() => setClipboard({ mode: "cut", paths: activePane.selected })}
          onPaste={handlePaste}
          onMoveTo={() => setPickerState({ mode: "move", sources: activePane.selected })}
          onCopyTo={() => setPickerState({ mode: "copy", sources: activePane.selected })}
          onRename={() => contextMenu.target && handleRename(contextMenu.target)}
          onDelete={() => handleDelete(activePane.selected)}
          onOpen={() => {
            if (!contextMenu.target) return;
            if (contextMenu.target.is_dir) navigatePane(activeTab.activePane, contextMenu.target.path);
            else invoke("open_item", { path: contextMenu.target.path });
          }}
          onRunAsAdmin={() => {
            if (contextMenu.target) invoke("run_as_admin", { path: contextMenu.target.path });
          }}
          onOpenTerminal={() =>
            invoke("open_in_terminal", {
              dir: contextMenu.target?.is_dir ? contextMenu.target.path : activePane.path,
            })
          }
          onOpenTerminalAsAdmin={() =>
            invoke("open_terminal_as_admin", {
              dir: contextMenu.target?.is_dir ? contextMenu.target.path : activePane.path,
            })
          }
          onToggleTag={async (tagId) => {
            if (!contextMenu.target) return;
            const next = await invoke<TagStore>("toggle_item_tag", {
              path: contextMenu.target.path,
              tagId,
            });
            setTagStore(next);
          }}
          onTogglePin={() => contextMenu.target && togglePinItem(contextMenu.target)}
          onCreateShortcut={() =>
            contextMenu.target &&
            invoke("create_desktop_shortcut", { targetPath: contextMenu.target.path })
          }
          onCompress={() => handleCompress(activePane.selected)}
          onExtractHere={() => contextMenu.target && handleExtract(contextMenu.target.path, false)}
          onExtractToFolder={() => contextMenu.target && handleExtract(contextMenu.target.path, true)}
          onNewFolder={handleNewFolder}
          onNewFile={handleNewFile}
        />
      )}

      {/* In-App Folder Picker Modal */}
      {pickerState && (
        <FolderPickerModal
          mode={pickerState.mode}
          sources={pickerState.sources}
          drives={drives}
          initialPath={activePane.path}
          defaultVerify={settings.verifyMoves}
          onConfirm={(dest, verify, exclude) => {
            startQuickSyncTransfer(
              pickerState.sources,
              dest,
              pickerState.mode === "move",
              verify,
              exclude
            );
            setPickerState(null);
          }}
          onClose={() => setPickerState(null)}
        />
      )}

      {/* Floating Progress Toast & Quick Sync Power Panel */}
      <TransferPanel
        jobs={jobs}
        open={transfersOpen}
        currentDir={activePane.path}
        onOpenChange={setTransfersOpen}
        onCancelJob={(id) => invoke("cancel_transfer", { jobId: id })}
        onClearDone={() => setJobs((prev) => prev.filter((j) => !j.done))}
      />

      {/* Settings Modal */}
      {settingsOpen && (
        <SettingsModal
          settings={settings}
          systemThreads={systemThreads}
          onChange={setSettings}
          onClose={() => setSettingsOpen(false)}
        />
      )}

      {/* Custom Fluent Confirm / Prompt Dialog (no native Tauri alerts) */}
      {dialog && <FluentDialog dialog={dialog} onClose={() => setDialog(null)} />}

      {/* Floating Drag Ghost Badge */}
      {dragState && (
        <div
          className="drag-ghost"
          style={{ left: dragState.x + 14, top: dragState.y + 14 }}
        >
          <Folder size={15} color="#f5c242" fill="#f5c242" />
          <span>
            Move {dragState.paths.length} item{dragState.paths.length > 1 ? "s" : ""}
          </span>
        </div>
      )}
    </div>
  );
}
