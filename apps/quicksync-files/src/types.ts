export interface DriveInfo {
  name: string;
  mount_point: string;
  file_system: string;
  total_bytes: number;
  available_bytes: number;
  used_bytes: number;
  is_removable: boolean;
}

export interface QuickAccessItem {
  id: string;
  label: string;
  path: string;
  icon: string;
}

export interface FileEntry {
  name: string;
  path: string;
  is_dir: boolean;
  size: number;
  modified_ms: number;
  extension: string;
  is_hidden: boolean;
}

export interface TrashEntry {
  id: string;
  name: string;
  original_parent: string;
  deleted_ms: number;
}

export interface TagDef {
  id: string;
  name: string;
  color: string;
}

export interface TagStore {
  tags: TagDef[];
  assignments: Record<string, string[]>;
}

export interface ShellMenuItem {
  id: string;
  label: string;
  command: string;
}

export interface TransferJob {
  job_id: number;
  operation: string;
  phase: string;
  total_files: number;
  files_done: number;
  total_bytes: number;
  bytes_done: number;
  speed_mib_s: number;
  done: boolean;
  error: string | null;
}

export type ThemeMode = "system" | "light" | "dark";
export type ViewMode = "details" | "grid";
export type DensityMode = "comfortable" | "compact";

export interface AppSettings {
  theme: ThemeMode;
  accent: string;
  density: DensityMode;
  showHidden: boolean;
  threads: number;
  verifyMoves: boolean;
}

export function formatBytes(bytes: number): string {
  if (bytes === 0) return "0 B";
  const units = ["B", "KiB", "MiB", "GiB", "TiB"];
  let val = bytes;
  let i = 0;
  while (val >= 1024 && i < units.length - 1) {
    val /= 1024;
    i++;
  }
  return i === 0 ? `${bytes} B` : `${val.toFixed(2)} ${units[i]}`;
}

export function formatDate(ms: number): string {
  if (!ms) return "—";
  return new Date(ms).toLocaleString(undefined, {
    year: "numeric",
    month: "short",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
  });
}
