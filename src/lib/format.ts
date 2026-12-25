import type { CheckResult, ErrorKind, RecoveryAction, ToolId } from "./types";

const EM_DASH = "—";
const BYTE_UNITS = ["B", "KB", "MB", "GB", "TB"] as const;

export function formatBytes(bytes?: number | null): string {
  if (bytes === null || bytes === undefined || !Number.isFinite(bytes) || bytes < 0) {
    return EM_DASH;
  }
  if (bytes === 0) {
    return "0 B";
  }

  let value = bytes;
  let unitIndex = 0;
  while (value >= 1024 && unitIndex < BYTE_UNITS.length - 1) {
    value /= 1024;
    unitIndex += 1;
  }

  if (unitIndex === 0) {
    return `${Math.round(value)} B`;
  }
  if (unitIndex >= 3) {
    return `${value.toFixed(2)} ${BYTE_UNITS[unitIndex]}`;
  }
  return `${value.toFixed(1)} ${BYTE_UNITS[unitIndex]}`;
}

export function formatSpeed(bps?: number | null): string {
  if (bps === null || bps === undefined || !Number.isFinite(bps) || bps < 0) {
    return EM_DASH;
  }
  return `${formatBytes(bps)}/s`;
}

export function formatDuration(secs?: number | null): string {
  if (secs === null || secs === undefined || !Number.isFinite(secs) || secs < 0) {
    return EM_DASH;
  }
  const total = Math.floor(secs);
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const seconds = total % 60;

  if (hours > 0) {
    return `${hours}:${String(minutes).padStart(2, "0")}:${String(seconds).padStart(2, "0")}`;
  }
  return `${minutes}:${String(seconds).padStart(2, "0")}`;
}

export function formatEta(secs?: number | null): string {
  if (secs === null || secs === undefined || !Number.isFinite(secs) || secs < 0) {
    return EM_DASH;
  }
  const total = Math.floor(secs);
  if (total < 60) {
    return `${total}s`;
  }
  return formatDuration(total);
}

export function errorKindLabel(kind: ErrorKind): string {
  switch (kind) {
    case "extractor_broken":
      return "ตัวดึงข้อมูลอาจล้าสมัยหรือไม่รองรับลิงก์นี้";
    case "auth_required":
      return "ต้องเข้าสู่ระบบหรือใช้ Cookies เพื่อเข้าถึงวิดีโอ";
    case "cookie_access_error":
      return "อ่าน Cookies จากเบราว์เซอร์ไม่สำเร็จ";
    case "rate_limited":
      return "ถูกจำกัดความถี่ชั่วคราว (Rate Limited)";
    case "network_error":
      return "เชื่อมต่อเครือข่ายไม่สำเร็จ";
    case "disk_full":
      return "พื้นที่ดิสก์ไม่เพียงพอ";
    case "unsupported_js_runtime_flag":
      return "yt-dlp รุ่นนี้ไม่รองรับตัวเลือก JS Runtime";
    case "cancelled":
      return "ยกเลิกแล้ว";
    case "unknown":
      return "เกิดข้อผิดพลาดที่ไม่ทราบสาเหตุ";
  }
}

export function errorRecoveryAction(kind: ErrorKind): RecoveryAction {
  switch (kind) {
    case "extractor_broken":
    case "unsupported_js_runtime_flag":
      return "update_ytdlp";
    case "auth_required":
    case "cookie_access_error":
      return "open_cookies";
    case "disk_full":
      return "change_dir";
    case "network_error":
    case "rate_limited":
      return "retry";
    case "cancelled":
    case "unknown":
      return "none";
  }
}

export function pruneResolvedToolUpdates(
  updates: CheckResult[],
  toolId: ToolId,
): CheckResult[] {
  const resolvedIds: ToolId[] =
    toolId === "ffmpeg" ? ["ffmpeg", "ffprobe"] : [toolId];
  return updates.filter(
    (entry) =>
      !(entry.status === "update_available" && resolvedIds.includes(entry.tool_id)),
  );
}

export function isChromiumCookiesBrowser(browser?: string | null): boolean {
  return browser === "chrome" || browser === "edge" || browser === "brave";
}

export function cookieAccessHint(detail?: string | null): string {
  const lower = (detail ?? "").toLowerCase();
  if (
    lower.includes("could not copy") ||
    lower.includes("database is locked") ||
    lower.includes("lock")
  ) {
    return "เบราว์เซอร์สาย Chromium (Chrome, Edge, Brave) บน Windows จะล็อกไฟล์ Cookies ขณะเปิดใช้งาน แนะนำให้ Export ไฟล์ cookies.txt (ด้วยส่วนขยาย Get cookies.txt LOCALLY) หรือเปลี่ยนไปใช้ Firefox หรือปิดเบราว์เซอร์ให้สนิทแล้วลองใหม่";
  }
  if (
    lower.includes("dpapi") ||
    lower.includes("decrypt") ||
    lower.includes("app-bound")
  ) {
    return "เบราว์เซอร์สาย Chromium รุ่นใหม่บน Windows เข้ารหัส Cookies แบบ App-Bound ทำให้ yt-dlp ถอดรหัสโดยตรงไม่ได้ แนะนำให้ใช้ไฟล์ cookies.txt แทน หรือใช้ Firefox";
  }
  return "ไม่สามารถอ่าน Cookies จากเบราว์เซอร์ได้ แนะนำให้ใช้ไฟล์ cookies.txt (Export ด้วยส่วนขยาย Get cookies.txt LOCALLY) หรือใช้ Firefox แทน";
}

export function dedupeErrorLines(detail?: string | null): string {
  if (!detail) {
    return "";
  }
  const kept: string[] = [];
  let prevTrimmed: string | null = null;
  for (const rawLine of detail.split(/\r?\n/)) {
    const line = rawLine.trimEnd();
    const trimmed = line.trim();
    if (prevTrimmed !== null && trimmed === prevTrimmed) {
      continue;
    }
    kept.push(line);
    prevTrimmed = trimmed;
  }
  return kept.join("\n").trim();
}

export function extractUrlsFromText(raw?: string | null): string[] {
  if (!raw) {
    return [];
  }
  const matches = raw.match(/https?:\/\/[^\s<>"']+/gi) ?? [];
  const seen = new Set<string>();
  const urls: string[] = [];
  for (const match of matches) {
    const cleaned = match.replace(/[),.\]>!?;:]+$/g, "");
    if (cleaned && !seen.has(cleaned)) {
      seen.add(cleaned);
      urls.push(cleaned);
    }
  }
  return urls;
}

export function isValidClipTimestamp(raw?: string | null): boolean {
  const trimmed = (raw ?? "").trim();
  if (!trimmed) {
    return true;
  }
  const parts = trimmed.split(":");
  if (parts.length < 1 || parts.length > 3) {
    return false;
  }
  for (let i = 0; i < parts.length; i += 1) {
    const part = parts[i];
    if (i === parts.length - 1) {
      if (!/^\d+(?:\.\d+)?$/.test(part)) {
        return false;
      }
    } else if (!/^\d+$/.test(part)) {
      return false;
    }
  }
  return true;
}
