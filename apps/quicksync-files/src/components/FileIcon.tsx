import React from "react";
import {
  Disc,
  File,
  FileArchive,
  FileCode,
  FileSpreadsheet,
  FileText,
  Film,
  Folder,
  Image as ImageIcon,
  Music,
  Terminal,
  AppWindow,
} from "lucide-react";

interface Props {
  isDir: boolean;
  extension: string;
  size?: number;
  nativeIconUrl?: string;
}

const ARCHIVE_EXTS = new Set(["zip", "7z", "rar", "tar", "gz", "tgz", "bz2", "xz"]);
const IMAGE_EXTS = new Set(["png", "jpg", "jpeg", "gif", "webp", "svg", "bmp", "ico", "tif", "tiff"]);
const VIDEO_EXTS = new Set(["mp4", "mkv", "avi", "mov", "webm", "wmv", "flv", "m4v"]);
const AUDIO_EXTS = new Set(["mp3", "wav", "flac", "ogg", "m4a", "aac", "wma"]);
const CODE_EXTS = new Set([
  "rs", "ts", "tsx", "js", "jsx", "py", "c", "cpp", "h", "hpp", "cs", "go", "java",
  "json", "toml", "yaml", "yml", "xml", "html", "css", "scss", "sql", "lua", "rb", "php",
]);
const SCRIPT_EXTS = new Set(["ps1", "sh", "bat", "cmd", "bash", "zsh"]);
const SHEET_EXTS = new Set(["xls", "xlsx", "csv", "ods"]);
const DOC_EXTS = new Set(["doc", "docx", "txt", "md", "rtf", "odt", "log"]);
const DISC_EXTS = new Set(["iso", "img", "vhd", "vhdx", "dmg"]);
const APP_EXTS = new Set(["exe", "msi", "lnk", "appimage", "deb", "rpm"]);

export const FileIcon: React.FC<Props> = ({ isDir, extension, size = 16, nativeIconUrl }) => {
  if (isDir) {
    return <Folder size={size} color="#f5c242" fill="#f5c242" strokeWidth={1.4} />;
  }

  if (nativeIconUrl) {
    return (
      <img
        src={nativeIconUrl}
        alt=""
        width={size}
        height={size}
        style={{ objectFit: "contain", flexShrink: 0, display: "block" }}
        draggable={false}
      />
    );
  }

  const ext = extension.toLowerCase();

  if (ARCHIVE_EXTS.has(ext)) {
    return <FileArchive size={size} color="#f59e0b" fill="#f59e0b28" />;
  }
  if (ext === "pdf") {
    return <FileText size={size} color="#ef4444" fill="#ef444428" />;
  }
  if (SHEET_EXTS.has(ext)) {
    return <FileSpreadsheet size={size} color="#22c55e" fill="#22c55e28" />;
  }
  if (DOC_EXTS.has(ext)) {
    return <FileText size={size} color="#60a5fa" fill="#60a5fa28" />;
  }
  if (IMAGE_EXTS.has(ext)) {
    return <ImageIcon size={size} color="#38bdf8" fill="#38bdf828" />;
  }
  if (VIDEO_EXTS.has(ext)) {
    return <Film size={size} color="#a78bfa" fill="#a78bfa28" />;
  }
  if (AUDIO_EXTS.has(ext)) {
    return <Music size={size} color="#fb7185" fill="#fb718528" />;
  }
  if (SCRIPT_EXTS.has(ext)) {
    return <Terminal size={size} color="#2dd4bf" />;
  }
  if (CODE_EXTS.has(ext)) {
    return <FileCode size={size} color="#38bdf8" />;
  }
  if (DISC_EXTS.has(ext)) {
    return <Disc size={size} color="#cbd5e1" fill="#94a3b833" />;
  }
  if (APP_EXTS.has(ext)) {
    return <AppWindow size={size} color="#38bdf8" fill="#38bdf828" />;
  }

  return <File size={size} color="#cbd5e1" fill="#47556944" />;
};
