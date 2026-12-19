<script lang="ts">
  import { formatBytes } from "../lib/format";
  import type { FormatOption } from "../lib/types";

  type SortKey = "resolution" | "codec" | "bitrate" | "size" | "ext";
  type SortDir = "asc" | "desc";
  type KindFilter = "all" | "muxed" | "video" | "audio";

  interface Props {
    formats: FormatOption[];
    selectedVideoId?: string | null;
    selectedAudioId?: string | null;
    onSelectVideo?: (formatId: string | null) => void;
    onSelectAudio?: (formatId: string | null) => void;
    onSelectSingle?: (format: FormatOption) => void;
  }

  let {
    formats,
    selectedVideoId = null,
    selectedAudioId = null,
    onSelectVideo,
    onSelectAudio,
    onSelectSingle,
  }: Props = $props();

  let sortKey = $state<SortKey>("resolution");
  let sortDir = $state<SortDir>("desc");
  let kindFilter = $state<KindFilter>("all");

  function bitrateValue(fmt: FormatOption): number {
    return fmt.tbr ?? fmt.abr ?? 0;
  }

  function codecText(fmt: FormatOption): string {
    const parts: string[] = [];
    if (fmt.vcodec) {
      parts.push(fmt.vcodec);
    }
    if (fmt.acodec) {
      parts.push(fmt.acodec);
    }
    return parts.length > 0 ? parts.join(" / ") : "—";
  }

  function resolutionText(fmt: FormatOption): string {
    if (fmt.is_audio_only) {
      return "Audio";
    }
    if (fmt.height) {
      const fps = fmt.fps && fmt.fps >= 45 ? ` ${Math.round(fmt.fps)}fps` : "";
      return `${fmt.height}p${fps}`;
    }
    return "—";
  }

  function kindBadge(fmt: FormatOption): string {
    if (fmt.is_audio_only) {
      return "A";
    }
    if (fmt.is_video_only) {
      return "V";
    }
    return "V+A";
  }

  const filteredAndSorted = $derived.by((): FormatOption[] => {
    const filtered = formats.filter((fmt) => {
      if (kindFilter === "audio") {
        return fmt.is_audio_only;
      }
      if (kindFilter === "video") {
        return fmt.is_video_only;
      }
      if (kindFilter === "muxed") {
        return !fmt.is_audio_only && !fmt.is_video_only;
      }
      return true;
    });

    const factor = sortDir === "asc" ? 1 : -1;
    return filtered.slice().sort((a, b) => {
      let cmp = 0;
      switch (sortKey) {
        case "resolution":
          cmp = (a.height ?? 0) - (b.height ?? 0);
          if (cmp === 0) {
            cmp = (a.fps ?? 0) - (b.fps ?? 0);
          }
          break;
        case "codec":
          cmp = codecText(a).localeCompare(codecText(b));
          break;
        case "bitrate":
          cmp = bitrateValue(a) - bitrateValue(b);
          break;
        case "size":
          cmp = (a.filesize ?? 0) - (b.filesize ?? 0);
          break;
        case "ext":
          cmp = a.ext.localeCompare(b.ext);
          break;
      }
      return cmp * factor;
    });
  });

  function toggleSort(key: SortKey): void {
    if (sortKey === key) {
      sortDir = sortDir === "asc" ? "desc" : "asc";
    } else {
      sortKey = key;
      sortDir = key === "codec" || key === "ext" ? "asc" : "desc";
    }
  }

  function sortIndicator(key: SortKey): string {
    if (sortKey !== key) {
      return "";
    }
    return sortDir === "asc" ? "↑" : "↓";
  }

  function isSelected(fmt: FormatOption): boolean {
    return selectedVideoId === fmt.format_id || selectedAudioId === fmt.format_id;
  }

  function handleRowClick(fmt: FormatOption): void {
    if (fmt.is_audio_only) {
      if (selectedAudioId === fmt.format_id) {
        onSelectAudio?.(null);
      } else {
        onSelectAudio?.(fmt.format_id);
        // If current video is muxed (already has audio), clear it so pairing makes sense.
        const currentVideo = formats.find((f) => f.format_id === selectedVideoId);
        if (currentVideo && !currentVideo.is_video_only) {
          onSelectVideo?.(null);
        }
      }
      return;
    }

    if (fmt.is_video_only) {
      if (selectedVideoId === fmt.format_id) {
        onSelectVideo?.(null);
      } else {
        onSelectVideo?.(fmt.format_id);
      }
      return;
    }

    // Muxed V+A stream: single-select clears any separate audio pairing.
    onSelectSingle?.(fmt);
    onSelectVideo?.(selectedVideoId === fmt.format_id ? null : fmt.format_id);
    onSelectAudio?.(null);
  }
</script>

<div class="matrix-shell">
  <div class="matrix-toolbar">
    <span class="matrix-heading">เลือกสตรีม (คลิก Video + Audio เพื่อจับคู่ได้)</span>
    <div class="seg-toggle" role="group" aria-label="กรองประเภทสตรีม">
      <button type="button" aria-pressed={kindFilter === "all"} onclick={() => (kindFilter = "all")}>
        ทั้งหมด ({formats.length})
      </button>
      <button type="button" aria-pressed={kindFilter === "muxed"} onclick={() => (kindFilter = "muxed")}>
        V+A
      </button>
      <button type="button" aria-pressed={kindFilter === "video"} onclick={() => (kindFilter = "video")}>
        Video
      </button>
      <button type="button" aria-pressed={kindFilter === "audio"} onclick={() => (kindFilter = "audio")}>
        Audio
      </button>
    </div>
  </div>

  <div class="matrix-scroll">
    <table class="matrix-table">
      <thead>
        <tr>
          <th class="col-sel" scope="col"><span class="sr-only">เลือก</span></th>
          <th scope="col">
            <button type="button" class="sort-btn" onclick={() => toggleSort("resolution")}>
              Resolution <span class="mono-num">{sortIndicator("resolution")}</span>
            </button>
          </th>
          <th scope="col">
            <button type="button" class="sort-btn" onclick={() => toggleSort("codec")}>
              VCodec / ACodec <span class="mono-num">{sortIndicator("codec")}</span>
            </button>
          </th>
          <th scope="col" class="num-col">
            <button type="button" class="sort-btn" onclick={() => toggleSort("bitrate")}>
              Bitrate <span class="mono-num">{sortIndicator("bitrate")}</span>
            </button>
          </th>
          <th scope="col" class="num-col">
            <button type="button" class="sort-btn" onclick={() => toggleSort("size")}>
              Est. Size <span class="mono-num">{sortIndicator("size")}</span>
            </button>
          </th>
          <th scope="col">
            <button type="button" class="sort-btn" onclick={() => toggleSort("ext")}>
              Container <span class="mono-num">{sortIndicator("ext")}</span>
            </button>
          </th>
        </tr>
      </thead>
      <tbody>
        {#each filteredAndSorted as fmt (fmt.format_id)}
          {@const selected = isSelected(fmt)}
          <tr
            class="hairline-row matrix-row"
            class:selected
            onclick={() => handleRowClick(fmt)}
            aria-selected={selected}
          >
            <td class="col-sel">
              <button
                type="button"
                class="row-radio"
                class:active={selected}
                aria-label={`เลือก ${fmt.format_id} ${fmt.label}`}
                aria-pressed={selected}
                onclick={(event) => {
                  event.stopPropagation();
                  handleRowClick(fmt);
                }}
              >
                <span class="badge" data-state={selected ? "ok" : undefined}>
                  {kindBadge(fmt)}
                </span>
              </button>
            </td>
            <td class="mono-num res-cell">{resolutionText(fmt)}</td>
            <td class="codec-cell" title={codecText(fmt)}>{codecText(fmt)}</td>
            <td class="mono-num num-col">
              {bitrateValue(fmt) > 0 ? `${Math.round(bitrateValue(fmt))}k` : "—"}
            </td>
            <td class="mono-num num-col">{formatBytes(fmt.filesize)}</td>
            <td class="mono-num ext-cell">{fmt.ext.toUpperCase()}</td>
          </tr>
        {:else}
          <tr>
            <td colspan="6" class="empty-cell">ไม่พบสตรีมในหมวดนี้</td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
</div>

<style>
  .matrix-shell {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .matrix-toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
  }

  .matrix-heading {
    font-size: 12px;
    font-weight: var(--weight-semibold);
    color: var(--color-muted);
  }

  .matrix-scroll {
    overflow-x: auto;
    max-height: 280px;
    overflow-y: auto;
    border-top: 1px solid var(--color-rule);
    border-bottom: 1px solid var(--color-rule);
  }

  .matrix-table {
    width: 100%;
    border-collapse: collapse;
    font-size: 12px;
  }

  .matrix-table thead th {
    position: sticky;
    top: 0;
    z-index: 1;
    background: var(--color-paper-2);
    border-bottom: 1px solid var(--color-rule);
    padding: var(--space-1) var(--space-2);
    text-align: left;
    font-weight: var(--weight-medium);
    color: var(--color-muted);
    white-space: nowrap;
  }

  .sort-btn {
    border: none;
    background: transparent;
    padding: 2px 0;
    cursor: pointer;
    color: inherit;
    font-weight: inherit;
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
  }

  .sort-btn:hover {
    color: var(--color-ink);
  }

  .sort-btn:focus-visible {
    outline: 2px solid var(--color-focus);
    outline-offset: 2px;
    border-radius: 2px;
  }

  .matrix-row {
    cursor: pointer;
  }

  .matrix-row.selected {
    background: var(--color-paper-2);
  }

  .matrix-row.selected td:first-child {
    box-shadow: inset 2px 0 0 var(--color-accent);
  }

  .matrix-table td {
    padding: var(--space-2);
    vertical-align: middle;
    color: var(--color-ink);
  }

  .col-sel {
    width: 56px;
  }

  .row-radio {
    border: none;
    background: transparent;
    padding: 0;
    cursor: pointer;
  }

  .row-radio:focus-visible {
    outline: 2px solid var(--color-focus);
    outline-offset: 2px;
    border-radius: var(--radius-frame);
  }

  .res-cell {
    font-weight: var(--weight-medium);
    white-space: nowrap;
  }

  .codec-cell {
    max-width: 180px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--color-muted);
  }

  .num-col {
    text-align: right;
    white-space: nowrap;
  }

  .ext-cell {
    color: var(--color-muted);
    white-space: nowrap;
  }

  .empty-cell {
    text-align: center;
    color: var(--color-muted);
    padding: var(--space-5);
  }
</style>
