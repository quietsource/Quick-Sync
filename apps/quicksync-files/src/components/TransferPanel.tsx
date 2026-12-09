import React, { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Loader2, CheckCircle2, XCircle, X, RefreshCw, ShieldCheck } from "lucide-react";
import { TransferJob, formatBytes } from "../types";

interface Props {
  jobs: TransferJob[];
  open: boolean;
  currentDir: string;
  onOpenChange: (open: boolean) => void;
  onCancelJob: (jobId: number) => void;
  onClearDone: () => void;
}

export const TransferPanel: React.FC<Props> = ({
  jobs,
  open,
  currentDir,
  onOpenChange,
  onCancelJob,
  onClearDone,
}) => {
  const [tab, setTab] = useState<"queue" | "sync" | "verify">("queue");
  const [srcPath, setSrcPath] = useState(currentDir);
  const [dstPath, setDstPath] = useState("");
  const [syncDelete, setSyncDelete] = useState(false);
  const [syncChecksum, setSyncChecksum] = useState(false);
  const [excludeStr, setExcludeStr] = useState("");
  const [verifyQuick, setVerifyQuick] = useState(false);

  const activeJobs = jobs.filter((j) => !j.done);
  const latestJob = activeJobs[0] || jobs[0];

  const handleRunSync = async () => {
    if (!srcPath.trim() || !dstPath.trim()) return;
    await invoke("start_sync", {
      source: srcPath.trim(),
      dest: dstPath.trim(),
      delete: syncDelete,
      checksum: syncChecksum,
      exclude: excludeStr.split(",").map((s) => s.trim()).filter(Boolean),
    });
    setTab("queue");
  };

  const handleRunVerify = async () => {
    if (!srcPath.trim() || !dstPath.trim()) return;
    await invoke("start_verify", {
      source: srcPath.trim(),
      dest: dstPath.trim(),
      quick: verifyQuick,
    });
    setTab("queue");
  };

  return (
    <>
      {/* Compact floating toast when panel is closed and there is an active job */}
      {!open && latestJob && !latestJob.done && (
        <div className="transfer-toast" onClick={() => onOpenChange(true)}>
          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between" }}>
            <div style={{ display: "flex", alignItems: "center", gap: 8, fontWeight: 500 }}>
              <Loader2 size={15} className="spin" color="var(--accent)" />
              <span>{latestJob.phase}</span>
            </div>
            <span style={{ fontSize: 12, color: "var(--accent)", fontWeight: 600 }}>
              {latestJob.speed_mib_s.toFixed(1)} MiB/s
            </span>
          </div>
          <div className="progress-track">
            <div
              className="progress-fill"
              style={{
                width: `${
                  latestJob.total_bytes > 0
                    ? Math.min(100, (latestJob.bytes_done / latestJob.total_bytes) * 100)
                    : 0
                }%`,
              }}
            />
          </div>
          <div style={{ display: "flex", justifyContent: "space-between", fontSize: 11.5, color: "var(--text-secondary)" }}>
            <span>
              {formatBytes(latestJob.bytes_done)} / {formatBytes(latestJob.total_bytes)}
            </span>
            <span>
              {latestJob.files_done}/{latestJob.total_files} files
            </span>
          </div>
        </div>
      )}

      {/* Full Quick Sync Power Panel Modal */}
      {open && (
        <div className="modal-backdrop" onClick={() => onOpenChange(false)}>
          <div className="modal-card" style={{ width: 640 }} onClick={(e) => e.stopPropagation()}>
            <div className="modal-header">
              <span>Quick Sync Engine — Transfers & Power Tools</span>
              <button className="icon-btn" onClick={() => onOpenChange(false)}>
                <X size={16} />
              </button>
            </div>

            <div style={{ display: "flex", gap: 6, padding: "10px 18px 0 18px", borderBottom: "1px solid var(--border-subtle)" }}>
              {(["queue", "sync", "verify"] as const).map((t) => (
                <button
                  key={t}
                  className={`btn ${tab === t ? "btn-primary" : ""}`}
                  style={{ borderRadius: "6px 6px 0 0", borderBottom: "none", textTransform: "capitalize" }}
                  onClick={() => setTab(t)}
                >
                  {t === "queue" ? `Queue (${jobs.length})` : t}
                </button>
              ))}
            </div>

            <div className="modal-body" style={{ minHeight: 280 }}>
              {tab === "queue" && (
                <>
                  {jobs.length === 0 ? (
                    <div style={{ textAlign: "center", color: "var(--text-muted)", padding: 40 }}>
                      No transfers yet. Copy, Move, or Paste files to see live Quick Sync throughput here.
                    </div>
                  ) : (
                    jobs.map((job) => {
                      const pct =
                        job.total_bytes > 0
                          ? Math.min(100, Math.round((job.bytes_done / job.total_bytes) * 100))
                          : job.done
                          ? 100
                          : 0;
                      return (
                        <div
                          key={job.job_id}
                          style={{
                            padding: 12,
                            borderRadius: 8,
                            background: "var(--bg-card)",
                            border: "1px solid var(--border-subtle)",
                          }}
                        >
                          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                            <div style={{ display: "flex", alignItems: "center", gap: 8, fontWeight: 500 }}>
                              {!job.done ? (
                                <Loader2 size={15} className="spin" color="var(--accent)" />
                              ) : job.error ? (
                                <XCircle size={15} color="#ef4444" />
                              ) : (
                                <CheckCircle2 size={15} color="#22c55e" />
                              )}
                              <span style={{ textTransform: "uppercase", fontSize: 11, color: "var(--text-muted)" }}>
                                {job.operation}
                              </span>
                              <span>{job.phase}</span>
                            </div>
                            <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                              <span style={{ fontSize: 12, color: "var(--accent)", fontWeight: 600 }}>
                                {job.speed_mib_s.toFixed(1)} MiB/s
                              </span>
                              {!job.done && (
                                <button className="btn" style={{ padding: "2px 8px", fontSize: 11 }} onClick={() => onCancelJob(job.job_id)}>
                                  Cancel
                                </button>
                              )}
                            </div>
                          </div>
                          <div className="progress-track">
                            <div className="progress-fill" style={{ width: `${pct}%` }} />
                          </div>
                          <div style={{ display: "flex", justifyContent: "space-between", fontSize: 11.5, color: "var(--text-secondary)" }}>
                            <span>
                              {pct}% · {formatBytes(job.bytes_done)} / {formatBytes(job.total_bytes)}
                            </span>
                            <span>
                              {job.files_done}/{job.total_files} files
                            </span>
                          </div>
                          {job.error && (
                            <div style={{ marginTop: 6, fontSize: 11.5, color: "#ef4444" }}>{job.error}</div>
                          )}
                        </div>
                      );
                    })
                  )}
                </>
              )}

              {tab === "sync" && (
                <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                  <label style={{ fontSize: 12, color: "var(--text-secondary)" }}>Source Directory</label>
                  <input
                    className="btn"
                    style={{ textAlign: "left" }}
                    value={srcPath}
                    onChange={(e) => setSrcPath(e.target.value)}
                    placeholder="e.g. F:\Dystopia"
                  />
                  <label style={{ fontSize: 12, color: "var(--text-secondary)" }}>Destination Directory</label>
                  <input
                    className="btn"
                    style={{ textAlign: "left" }}
                    value={dstPath}
                    onChange={(e) => setDstPath(e.target.value)}
                    placeholder="e.g. G:\Dystopia"
                  />
                  <label style={{ fontSize: 12, color: "var(--text-secondary)" }}>Exclude Patterns (comma-separated)</label>
                  <input
                    className="btn"
                    style={{ textAlign: "left" }}
                    value={excludeStr}
                    onChange={(e) => setExcludeStr(e.target.value)}
                    placeholder="/.tools, node_modules, *.tmp"
                  />
                  <div style={{ display: "flex", gap: 16 }}>
                    <label style={{ display: "flex", alignItems: "center", gap: 6 }}>
                      <input type="checkbox" checked={syncDelete} onChange={(e) => setSyncDelete(e.target.checked)} />
                      Mirror delete (--delete)
                    </label>
                    <label style={{ display: "flex", alignItems: "center", gap: 6 }}>
                      <input type="checkbox" checked={syncChecksum} onChange={(e) => setSyncChecksum(e.target.checked)} />
                      Compare by BLAKE3 (--checksum)
                    </label>
                  </div>
                  <button className="btn btn-primary" style={{ alignSelf: "flex-start", display: "flex", alignItems: "center", gap: 6 }} onClick={handleRunSync}>
                    <RefreshCw size={14} /> Run Quick Sync
                  </button>
                </div>
              )}

              {tab === "verify" && (
                <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                  <label style={{ fontSize: 12, color: "var(--text-secondary)" }}>Source Path</label>
                  <input
                    className="btn"
                    style={{ textAlign: "left" }}
                    value={srcPath}
                    onChange={(e) => setSrcPath(e.target.value)}
                  />
                  <label style={{ fontSize: 12, color: "var(--text-secondary)" }}>Destination Path</label>
                  <input
                    className="btn"
                    style={{ textAlign: "left" }}
                    value={dstPath}
                    onChange={(e) => setDstPath(e.target.value)}
                  />
                  <label style={{ display: "flex", alignItems: "center", gap: 6 }}>
                    <input type="checkbox" checked={verifyQuick} onChange={(e) => setVerifyQuick(e.target.checked)} />
                    Quick mode (size + mtime instead of full BLAKE3)
                  </label>
                  <button className="btn btn-primary" style={{ alignSelf: "flex-start", display: "flex", alignItems: "center", gap: 6 }} onClick={handleRunVerify}>
                    <ShieldCheck size={14} /> Verify Integrity
                  </button>
                </div>
              )}
            </div>

            <div className="modal-footer">
              {tab === "queue" && jobs.some((j) => j.done) && (
                <button className="btn" onClick={onClearDone}>
                  Clear Completed
                </button>
              )}
              <button className="btn btn-primary" onClick={() => onOpenChange(false)}>
                Close
              </button>
            </div>
          </div>
        </div>
      )}
    </>
  );
};
