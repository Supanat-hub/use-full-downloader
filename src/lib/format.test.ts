import { describe, expect, it } from "vitest";
import {
  cookieAccessHint,
  dedupeErrorLines,
  errorKindLabel,
  errorRecoveryAction,
  extractUrlsFromText,
  formatBytes,
  formatDuration,
  formatEta,
  formatSpeed,
  isChromiumCookiesBrowser,
  isValidClipTimestamp,
  pruneResolvedToolUpdates,
} from "./format";
import type { CheckResult, ErrorKind } from "./types";

describe("formatBytes", () => {
  it("returns em dash for null, undefined, NaN, or negative values", () => {
    expect(formatBytes(null)).toBe("—");
    expect(formatBytes(undefined)).toBe("—");
    expect(formatBytes(Number.NaN)).toBe("—");
    expect(formatBytes(-1)).toBe("—");
  });

  it("formats zero and small byte counts cleanly", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(512)).toBe("512 B");
  });

  it("formats binary units with sensible precision", () => {
    expect(formatBytes(1024)).toBe("1.0 KB");
    expect(formatBytes(1536)).toBe("1.5 KB");
    expect(formatBytes(1024 * 1024)).toBe("1.0 MB");
    expect(formatBytes(10.4 * 1024 * 1024)).toBe("10.4 MB");
    expect(formatBytes(2.5 * 1024 * 1024 * 1024)).toBe("2.50 GB");
    expect(formatBytes(1.25 * 1024 * 1024 * 1024 * 1024)).toBe("1.25 TB");
  });
});

describe("formatSpeed", () => {
  it("returns em dash for missing or invalid values", () => {
    expect(formatSpeed(null)).toBe("—");
    expect(formatSpeed(undefined)).toBe("—");
    expect(formatSpeed(-10)).toBe("—");
    expect(formatSpeed(Number.POSITIVE_INFINITY)).toBe("—");
  });

  it("appends /s to formatted byte rate", () => {
    expect(formatSpeed(0)).toBe("0 B/s");
    expect(formatSpeed(1024)).toBe("1.0 KB/s");
    expect(formatSpeed(5.2 * 1024 * 1024)).toBe("5.2 MB/s");
  });
});

describe("formatDuration", () => {
  it("returns em dash for null, undefined, negative, or non-finite values", () => {
    expect(formatDuration(null)).toBe("—");
    expect(formatDuration(undefined)).toBe("—");
    expect(formatDuration(-5)).toBe("—");
    expect(formatDuration(Number.NaN)).toBe("—");
  });

  it("formats mm:ss for durations under an hour", () => {
    expect(formatDuration(0)).toBe("0:00");
    expect(formatDuration(9)).toBe("0:09");
    expect(formatDuration(65)).toBe("1:05");
    expect(formatDuration(3599)).toBe("59:59");
    expect(formatDuration(65.9)).toBe("1:05");
  });

  it("formats hh:mm:ss for durations of an hour or more", () => {
    expect(formatDuration(3600)).toBe("1:00:00");
    expect(formatDuration(3661)).toBe("1:01:01");
    expect(formatDuration(36000 + 120 + 5)).toBe("10:02:05");
  });
});

describe("formatEta", () => {
  it("returns em dash for missing or invalid values", () => {
    expect(formatEta(null)).toBe("—");
    expect(formatEta(undefined)).toBe("—");
    expect(formatEta(-1)).toBe("—");
    expect(formatEta(Number.NaN)).toBe("—");
  });

  it("formats seconds, minutes, and hours concisely", () => {
    expect(formatEta(0)).toBe("0s");
    expect(formatEta(45)).toBe("45s");
    expect(formatEta(65)).toBe("1:05");
    expect(formatEta(3661)).toBe("1:01:01");
  });
});

describe("errorKindLabel", () => {
  const allKinds: ErrorKind[] = [
    "extractor_broken",
    "auth_required",
    "cookie_access_error",
    "rate_limited",
    "network_error",
    "disk_full",
    "unsupported_js_runtime_flag",
    "cancelled",
    "unknown",
  ];

  it("returns a non-empty Thai label for all 9 ErrorKind variants", () => {
    const labels = new Set<string>();
    for (const kind of allKinds) {
      const label = errorKindLabel(kind);
      expect(typeof label).toBe("string");
      expect(label.trim().length).toBeGreaterThan(0);
      labels.add(label);
    }
    expect(labels.size).toBe(allKinds.length);
  });
});

describe("errorRecoveryAction", () => {
  it("maps every ErrorKind to its expected recovery action", () => {
    expect(errorRecoveryAction("extractor_broken")).toBe("update_ytdlp");
    expect(errorRecoveryAction("auth_required")).toBe("open_cookies");
    expect(errorRecoveryAction("cookie_access_error")).toBe("open_cookies");
    expect(errorRecoveryAction("disk_full")).toBe("change_dir");
    expect(errorRecoveryAction("network_error")).toBe("retry");
    expect(errorRecoveryAction("rate_limited")).toBe("retry");
    expect(errorRecoveryAction("unsupported_js_runtime_flag")).toBe("update_ytdlp");
    expect(errorRecoveryAction("cancelled")).toBe("none");
    expect(errorRecoveryAction("unknown")).toBe("none");
  });
});

describe("pruneResolvedToolUpdates", () => {
  const sampleUpdate = (tool_id: "yt_dlp" | "ffmpeg" | "ffprobe" | "deno"): CheckResult => ({
    status: "update_available",
    tool_id,
    version: "9.9.9",
    channel: null,
    asset_name: "asset.bin",
    asset_url: "https://example.invalid/asset.bin",
    asset_size: 123,
    checksum_url: null,
    api_digest_sha256: null,
    etag: null,
  });

  it("removes only the resolved tool's update_available entry", () => {
    const updates: CheckResult[] = [
      sampleUpdate("yt_dlp"),
      sampleUpdate("deno"),
      { status: "up_to_date", version: "1.0.0" },
    ];
    const pruned = pruneResolvedToolUpdates(updates, "yt_dlp");
    expect(pruned).toHaveLength(2);
    expect(pruned.some((u) => u.status === "update_available" && u.tool_id === "yt_dlp")).toBe(false);
    expect(pruned.some((u) => u.status === "update_available" && u.tool_id === "deno")).toBe(true);
  });

  it("removes both ffmpeg and ffprobe update_available entries when ffmpeg is updated", () => {
    const updates: CheckResult[] = [
      sampleUpdate("ffmpeg"),
      sampleUpdate("ffprobe"),
      sampleUpdate("yt_dlp"),
    ];
    const pruned = pruneResolvedToolUpdates(updates, "ffmpeg");
    expect(pruned).toHaveLength(1);
    expect(pruned[0]).toMatchObject({ status: "update_available", tool_id: "yt_dlp" });
  });
});

describe("isChromiumCookiesBrowser", () => {
  it("returns true for chrome, edge, and brave", () => {
    expect(isChromiumCookiesBrowser("chrome")).toBe(true);
    expect(isChromiumCookiesBrowser("edge")).toBe(true);
    expect(isChromiumCookiesBrowser("brave")).toBe(true);
  });

  it("returns false for firefox, empty string, null, and undefined", () => {
    expect(isChromiumCookiesBrowser("firefox")).toBe(false);
    expect(isChromiumCookiesBrowser("")).toBe(false);
    expect(isChromiumCookiesBrowser(null)).toBe(false);
    expect(isChromiumCookiesBrowser(undefined)).toBe(false);
  });
});

describe("cookieAccessHint", () => {
  it("explains Chromium lock/copy errors with cookies.txt and Firefox options", () => {
    const copyHint = cookieAccessHint(
      "ERROR: Could not copy Chrome cookie database. See https://github.com/yt-dlp/yt-dlp/issues/7271",
    );
    expect(copyHint).toContain("Chromium");
    expect(copyHint).toContain("Windows");
    expect(copyHint).toContain("cookies.txt");
    expect(copyHint).toContain("Get cookies.txt LOCALLY");
    expect(copyHint).toContain("Firefox");
    expect(copyHint).toContain("ปิดเบราว์เซอร์");

    const lockHint = cookieAccessHint("sqlite3.OperationalError: database is locked");
    expect(lockHint).toContain("cookies.txt");
    expect(lockHint).toContain("Firefox");
  });

  it("explains DPAPI and App-Bound Encryption errors with cookies.txt and Firefox options", () => {
    const dpapiHint = cookieAccessHint("ERROR: Failed to decrypt with DPAPI");
    expect(dpapiHint).toContain("App-Bound");
    expect(dpapiHint).toContain("cookies.txt");
    expect(dpapiHint).toContain("Firefox");

    const appBoundHint = cookieAccessHint("ERROR: App-Bound encrypted cookie value");
    expect(appBoundHint).toContain("App-Bound");
    expect(appBoundHint).toContain("cookies.txt");
  });

  it("returns a non-empty Thai fallback recommending cookies.txt or Firefox", () => {
    for (const detail of ["", null, undefined, "ERROR: some generic cookie failure"]) {
      const hint = cookieAccessHint(detail);
      expect(hint.trim().length).toBeGreaterThan(0);
      expect(hint).toContain("cookies.txt");
      expect(hint).toContain("Firefox");
    }
  });
});

describe("dedupeErrorLines", () => {
  it("collapses exact consecutive duplicate lines", () => {
    const line = "ERROR: Could not copy Chrome cookie database. See https://github.com/yt-dlp/yt-dlp/issues/7271";
    expect(dedupeErrorLines(`${line}\n${line}\r\n`)).toBe(line);
  });

  it("preserves distinct lines in order and trims outer whitespace", () => {
    const raw = "\n  line one   \nline two  \nline two\nline one\n  ";
    expect(dedupeErrorLines(raw)).toBe("line one\nline two\nline one");
  });

  it("returns empty string for whitespace-only or empty input", () => {
    expect(dedupeErrorLines("")).toBe("");
    expect(dedupeErrorLines("   \n\t\r\n  ")).toBe("");
    expect(dedupeErrorLines(null)).toBe("");
    expect(dedupeErrorLines(undefined)).toBe("");
  });
});

describe("extractUrlsFromText", () => {
  it("extracts unique http/https URLs in order and trims trailing wrapper punctuation", () => {
    const raw = `
      https://youtu.be/abc123?t=10
      Check (https://www.youtube.com/watch?v=xyz&list=PL1), and https://youtu.be/abc123?t=10!
      <https://example.com/video.mp4>.
    `;
    expect(extractUrlsFromText(raw)).toEqual([
      "https://youtu.be/abc123?t=10",
      "https://www.youtube.com/watch?v=xyz&list=PL1",
      "https://example.com/video.mp4",
    ]);
  });

  it("returns empty array when no URLs are present", () => {
    expect(extractUrlsFromText("")).toEqual([]);
    expect(extractUrlsFromText("hello world ftp://example.com")).toEqual([]);
    expect(extractUrlsFromText(null)).toEqual([]);
  });
});

describe("isValidClipTimestamp", () => {
  it("treats empty values as valid (optional field)", () => {
    expect(isValidClipTimestamp("")).toBe(true);
    expect(isValidClipTimestamp("   ")).toBe(true);
    expect(isValidClipTimestamp(null)).toBe(true);
    expect(isValidClipTimestamp(undefined)).toBe(true);
  });

  it("accepts SS, MM:SS, and HH:MM:SS formats with optional decimal seconds", () => {
    expect(isValidClipTimestamp("45")).toBe(true);
    expect(isValidClipTimestamp("01:20")).toBe(true);
    expect(isValidClipTimestamp("1:02:30.5")).toBe(true);
  });

  it("rejects negative, alphabetic, or malformed timestamps", () => {
    expect(isValidClipTimestamp("-10")).toBe(false);
    expect(isValidClipTimestamp("01:ab")).toBe(false);
    expect(isValidClipTimestamp("01:02:03:04")).toBe(false);
    expect(isValidClipTimestamp("01:")).toBe(false);
  });
});
