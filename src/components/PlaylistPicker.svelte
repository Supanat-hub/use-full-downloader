<script lang="ts">
  import { formatDuration } from "../lib/format";
  import { playlistEntryKey } from "../lib/stores.svelte";
  import type { PlaylistEntry } from "../lib/types";

  interface KeyedEntry {
    key: string;
    index: number;
    entry: PlaylistEntry;
  }

  interface Props {
    entries: PlaylistEntry[];
    selectedIds: Set<string>;
    onChangeSelection: (next: Set<string>) => void;
  }

  let { entries, selectedIds, onChangeSelection }: Props = $props();

  let query = $state("");

  const keyedEntries = $derived.by((): KeyedEntry[] =>
    entries.map((entry, index) => ({
      key: playlistEntryKey(entry, index),
      index,
      entry,
    })),
  );

  const filteredEntries = $derived.by((): KeyedEntry[] => {
    const q = query.trim().toLowerCase();
    if (!q) {
      return keyedEntries;
    }
    return keyedEntries.filter(
      ({ entry }) =>
        entry.title.toLowerCase().includes(q) ||
        (entry.uploader?.toLowerCase().includes(q) ?? false),
    );
  });

  function toggleOne(key: string): void {
    const next = new Set(selectedIds);
    if (next.has(key)) {
      next.delete(key);
    } else {
      next.add(key);
    }
    onChangeSelection(next);
  }

  function selectAllVisible(): void {
    const next = new Set(selectedIds);
    for (const item of filteredEntries) {
      next.add(item.key);
    }
    onChangeSelection(next);
  }

  function clearAll(): void {
    onChangeSelection(new Set());
  }
</script>

<div class="picker-shell">
  <div class="picker-toolbar">
    <input
      type="search"
      class="input-field picker-search"
      placeholder="ค้นหารายการในเพลย์ลิสต์..."
      bind:value={query}
      aria-label="ค้นหารายการในเพลย์ลิสต์"
    />
    <span class="picker-count mono-num">
      เลือก {selectedIds.size} / {entries.length}
    </span>
    <button type="button" class="btn" onclick={selectAllVisible} disabled={filteredEntries.length === 0}>
      เลือกทั้งหมด
    </button>
    <button type="button" class="btn btn-ghost" onclick={clearAll} disabled={selectedIds.size === 0}>
      ล้างที่เลือก
    </button>
  </div>

  <div class="picker-list" role="group" aria-label="รายการในเพลย์ลิสต์">
    {#each filteredEntries as item (item.key)}
      {@const checked = selectedIds.has(item.key)}
      <label class="hairline-row picker-row">
        <input
          type="checkbox"
          class="picker-checkbox"
          checked={checked}
          onchange={() => toggleOne(item.key)}
        />
        <span class="picker-index mono-num">{item.index + 1}</span>
        <span class="picker-meta">
          <span class="picker-title">{item.entry.title}</span>
          {#if item.entry.uploader}
            <span class="picker-uploader">{item.entry.uploader}</span>
          {/if}
        </span>
        <span class="picker-duration mono-num">{formatDuration(item.entry.duration)}</span>
      </label>
    {:else}
      <div class="picker-empty">ไม่พบรายการที่ตรงกับคำค้น</div>
    {/each}
  </div>
</div>

<style>
  .picker-shell {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .picker-toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
  }

  .picker-search {
    flex: 1;
    min-width: 180px;
  }

  .picker-count {
    font-size: 12px;
    color: var(--color-muted);
    white-space: nowrap;
  }

  .picker-list {
    max-height: 280px;
    overflow-y: auto;
    border-top: 1px solid var(--color-rule);
    border-bottom: 1px solid var(--color-rule);
  }

  .picker-row {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-2);
    cursor: pointer;
  }

  .picker-checkbox {
    width: 15px;
    height: 15px;
    accent-color: var(--color-accent);
    flex-shrink: 0;
  }

  .picker-index {
    width: 28px;
    font-size: 11px;
    color: var(--color-neutral);
    text-align: right;
    flex-shrink: 0;
  }

  .picker-meta {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }

  .picker-title {
    font-size: 13px;
    color: var(--color-ink);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .picker-uploader {
    font-size: 11px;
    color: var(--color-muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .picker-duration {
    font-size: 12px;
    color: var(--color-muted);
    flex-shrink: 0;
  }

  .picker-empty {
    padding: var(--space-5);
    text-align: center;
    font-size: 13px;
    color: var(--color-muted);
  }
</style>
