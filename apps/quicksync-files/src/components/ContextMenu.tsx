import React, { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  Copy,
  Scissors,
  ClipboardPaste,
  Trash2,
  Edit3,
  FolderInput,
  FolderOutput,
  FolderPlus,
  FilePlus,
  Pin,
  PinOff,
  Link2,
  FileArchive,
  FolderArchive,
  Shield,
  Terminal,
  ExternalLink,
  Tag,
} from "lucide-react";
import { FileEntry, ShellMenuItem, TagStore } from "../types";

interface Props {
  x: number;
  y: number;
  target: FileEntry | null;
  currentDir: string;
  hasClipboard: boolean;
  isPinned: boolean;
  tagStore: TagStore;
  onClose: () => void;
  onCopy: () => void;
  onCut: () => void;
  onPaste: () => void;
  onMoveTo: () => void;
  onCopyTo: () => void;
  onRename: () => void;
  onDelete: () => void;
  onOpen: () => void;
  onRunAsAdmin: () => void;
  onOpenTerminal: () => void;
  onOpenTerminalAsAdmin: () => void;
  onToggleTag: (tagId: string) => void;
  onTogglePin: () => void;
  onCreateShortcut: () => void;
  onCompress: () => void;
  onExtractHere: () => void;
  onExtractToFolder: () => void;
  onNewFolder: () => void;
  onNewFile: () => void;
}

export const ContextMenu: React.FC<Props> = ({
  x,
  y,
  target,
  currentDir,
  hasClipboard,
  isPinned,
  tagStore,
  onClose,
  onCopy,
  onCut,
  onPaste,
  onMoveTo,
  onCopyTo,
  onRename,
  onDelete,
  onOpen,
  onRunAsAdmin,
  onOpenTerminal,
  onOpenTerminalAsAdmin,
  onToggleTag,
  onTogglePin,
  onCreateShortcut,
  onCompress,
  onExtractHere,
  onExtractToFolder,
  onNewFolder,
  onNewFile,
}) => {
  const [shellItems, setShellItems] = useState<ShellMenuItem[]>([]);
  const [showTags, setShowTags] = useState(false);

  useEffect(() => {
    invoke<ShellMenuItem[]>("get_shell_context_menu", {
      isDir: target ? target.is_dir : true,
      isBackground: !target,
    })
      .then(setShellItems)
      .catch(() => setShellItems([]));
  }, [target]);

  const clampedX = Math.min(x, window.innerWidth - 250);
  const clampedY = Math.min(y, window.innerHeight - 420);
  const itemTags = target ? tagStore.assignments[target.path] || [] : [];
  const ARCHIVE_EXTS = ["zip", "7z", "tar", "gz", "tgz", "rar", "bz2", "xz"];
  const EXEC_EXTS = ["exe", "msi", "bat", "cmd", "ps1", "msc", "com", "lnk", "vbs", "sh", "appimage"];
  const isArchive = !!(target && !target.is_dir && ARCHIVE_EXTS.includes(target.extension.toLowerCase()));
  const isExecutable = !!(target && !target.is_dir && EXEC_EXTS.includes(target.extension.toLowerCase()));

  return (
    <div
      className="context-menu"
      style={{ left: Math.max(8, clampedX), top: Math.max(8, clampedY) }}
      onClick={(e) => e.stopPropagation()}
    >
      {/* Windows 11-style quick action icon bar (only shown when actions exist) */}
      {(target || hasClipboard) && (
        <div className="context-quick-bar">
          {target && (
            <>
              <button className="icon-btn" title="Cut (Ctrl+X)" onClick={() => { onCut(); onClose(); }}>
                <Scissors size={15} />
              </button>
              <button className="icon-btn" title="Copy (Ctrl+C)" onClick={() => { onCopy(); onClose(); }}>
                <Copy size={15} />
              </button>
            </>
          )}
          {hasClipboard && (
            <button className="icon-btn" title="Paste via Quick Sync (Ctrl+V)" onClick={() => { onPaste(); onClose(); }}>
              <ClipboardPaste size={15} />
            </button>
          )}
          {target && (
            <>
              <button className="icon-btn" title="Rename (F2)" onClick={() => { onRename(); onClose(); }}>
                <Edit3 size={15} />
              </button>
              <button className="icon-btn" title="Delete (Del)" onClick={() => { onDelete(); onClose(); }}>
                <Trash2 size={15} color="#ef4444" />
              </button>
            </>
          )}
        </div>
      )}

      {target && (
        <>
          <button className="context-item" onClick={() => { onOpen(); onClose(); }}>
            <ExternalLink size={14} /> Open
          </button>
          {isExecutable && (
            <button className="context-item" onClick={() => { onRunAsAdmin(); onClose(); }}>
              <Shield size={14} color="#38bdf8" /> Run as administrator
            </button>
          )}
          <button className="context-item" onClick={() => { onMoveTo(); onClose(); }}>
            <FolderOutput size={14} color="var(--accent)" /> <strong>Move to...</strong>
          </button>
          <button className="context-item" onClick={() => { onCopyTo(); onClose(); }}>
            <FolderInput size={14} color="var(--accent)" /> Copy to...
          </button>
          <button className="context-item" onClick={() => { onTogglePin(); onClose(); }}>
            {isPinned ? <PinOff size={14} /> : <Pin size={14} />}
            {isPinned ? "Unpin from Home" : "Pin to Home"}
          </button>
          <button className="context-item" onClick={() => { onCreateShortcut(); onClose(); }}>
            <Link2 size={14} /> Create Desktop Shortcut
          </button>
          <div className="context-sep" />
          <button className="context-item" onClick={() => { onCompress(); onClose(); }}>
            <FileArchive size={14} color="#f5c242" /> Compress to ZIP
          </button>
          {isArchive && (
            <>
              <button className="context-item" onClick={() => { onExtractHere(); onClose(); }}>
                <FolderArchive size={14} color="var(--accent)" /> Extract Here
              </button>
              <button className="context-item" onClick={() => { onExtractToFolder(); onClose(); }}>
                <FolderArchive size={14} color="var(--accent)" /> Extract to folder...
              </button>
            </>
          )}
          <div className="context-sep" />
          <button className="context-item" onClick={() => setShowTags((s) => !s)}>
            <Tag size={14} /> Tags {itemTags.length > 0 ? `(${itemTags.length})` : ""}
          </button>
          {showTags && (
            <div style={{ padding: "4px 8px", display: "flex", flexWrap: "wrap", gap: 4 }}>
              {tagStore.tags.map((t) => {
                const active = itemTags.includes(t.id);
                return (
                  <button
                    key={t.id}
                    className="tag-pill"
                    style={{
                      cursor: "pointer",
                      borderColor: active ? t.color : "var(--border-subtle)",
                      background: active ? `${t.color}22` : "var(--bg-card)",
                    }}
                    onClick={() => onToggleTag(t.id)}
                  >
                    <span className="tag-dot" style={{ background: t.color }} />
                    {t.name}
                  </button>
                );
              })}
            </div>
          )}
          <div className="context-sep" />
        </>
      )}

      {!target && currentDir && !currentDir.startsWith("tag:") && (
        <>
          <button className="context-item" onClick={() => { onNewFolder(); onClose(); }}>
            <FolderPlus size={14} color="#f5c242" /> New Folder
          </button>
          <button className="context-item" onClick={() => { onNewFile(); onClose(); }}>
            <FilePlus size={14} color="var(--text-secondary)" /> New Text File
          </button>
          <div className="context-sep" />
        </>
      )}

      <button className="context-item" onClick={() => { onOpenTerminal(); onClose(); }}>
        <Terminal size={14} /> Open in Terminal
      </button>
      {(!target || target.is_dir) && (
        <button className="context-item" onClick={() => { onOpenTerminalAsAdmin(); onClose(); }}>
          <Shield size={14} color="#38bdf8" /> Open Terminal as Administrator
        </button>
      )}

      {/* Registered OS Shell Context Menu items (e.g., Open with Code, Git Bash, etc.) */}
      {shellItems.length > 0 && (
        <>
          <div className="context-sep" />
          <div style={{ padding: "2px 10px", fontSize: 10.5, color: "var(--text-muted)", textTransform: "uppercase" }}>
            System Apps
          </div>
          {shellItems.slice(0, 8).map((item) => (
            <button
              key={item.id}
              className="context-item"
              onClick={() => {
                invoke("invoke_shell_menu_item", {
                  commandTemplate: item.command,
                  targetPath: target ? target.path : currentDir,
                }).catch(() => {});
                onClose();
              }}
            >
              <ExternalLink size={13} color="var(--text-secondary)" />
              <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                {item.label}
              </span>
            </button>
          ))}
        </>
      )}
    </div>
  );
};
