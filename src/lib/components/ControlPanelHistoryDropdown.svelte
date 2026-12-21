<script lang="ts">
  // Collapsible dual-history dropdown for the Control Panel cockpit header:
  //   1. Input Admin — every scoring/decision action triggered by the operator
  //   2. Mouse Stick — judge stick signals (including 1-judge, YAME, HANTEI, Uji Stick)
  // Stays closed by default so the scoring cockpit remains uncluttered.
  import { LEVEL_SHORT, type StickHistoryRow, type StickState } from "$lib/judgeSticks";
  import type { AdminScoreLogEntry } from "$lib/scoringHistory";

  let {
    open = $bindable(false),
    activeTab = $bindable<"admin" | "stick">("admin"),
    adminHistory = [],
    stickHistory = [],
    isKata = false,
    mouseMode = false,
    onClearAdminHistory,
  }: {
    open?: boolean;
    activeTab?: "admin" | "stick";
    adminHistory?: AdminScoreLogEntry[];
    stickHistory?: StickHistoryRow[];
    isKata?: boolean;
    mouseMode?: boolean;
    onClearAdminHistory?: () => void;
  } = $props();

  let totalCount = $derived(adminHistory.length + stickHistory.length);
  let triggerEl = $state<HTMLButtonElement | null>(null);
  let panelStyle = $state<string>("");

  function updatePanelPosition() {
    if (!triggerEl || typeof window === "undefined") return;
    const rect = triggerEl.getBoundingClientRect();
    const margin = 12;
    const width = Math.min(480, window.innerWidth - margin * 2);
    // Right-align when there is room to the left; otherwise left-align under the button.
    let left = rect.right >= width + margin ? rect.right - width : rect.left;
    left = Math.max(margin, Math.min(left, window.innerWidth - width - margin));
    const top = Math.min(rect.bottom + 8, window.innerHeight - 180);
    const maxHeight = Math.max(220, window.innerHeight - top - margin);
    panelStyle = `left:${Math.round(left)}px;top:${Math.round(top)}px;width:${Math.round(width)}px;max-height:${Math.round(maxHeight)}px;`;
  }

  $effect(() => {
    if (!open) return;
    updatePanelPosition();
    const onViewportChange = () => updatePanelPosition();
    window.addEventListener("resize", onViewportChange);
    window.addEventListener("scroll", onViewportChange, true);
    return () => {
      window.removeEventListener("resize", onViewportChange);
      window.removeEventListener("scroll", onViewportChange, true);
    };
  });

  function voteLabel(v: StickState["votes"][number], isHanteiVote = false): string {
    if (!v) return "-";
    const side = v.side === "aka" ? "AKA" : "AO";
    return isHanteiVote ? side : `${side} ${LEVEL_SHORT[v.level]}`;
  }

  function modeBadge(mode: StickHistoryRow["mode"]): { text: string; cls: string } | null {
    if (mode === "check") return { text: "UJI", cls: "bg-amber-500/20 text-amber-300 border-amber-500/40" };
    if (mode === "hantei") return { text: "HANTEI", cls: "bg-rose-500/20 text-rose-200 border-rose-500/40" };
    if (mode === "yame") return { text: "YAME", cls: "bg-zinc-700/60 text-zinc-300 border-white/15" };
    return null;
  }

  function sideBadge(side: AdminScoreLogEntry["side"]): { label: string; cls: string } {
    if (side === "aka") {
      return { label: "AKA", cls: "bg-red-600/20 text-red-300 border-red-500/40" };
    }
    if (side === "ao") {
      return { label: "AO", cls: "bg-blue-600/20 text-blue-300 border-blue-500/40" };
    }
    return { label: "NETRAL", cls: "bg-white/[0.06] text-zinc-300 border-white/15" };
  }
</script>

<div class="relative">
  <button
    bind:this={triggerEl}
    type="button"
    onclick={() => (open = !open)}
    aria-expanded={open}
    aria-haspopup="dialog"
    class="px-2.5 py-1.5 rounded-lg text-xs font-mono font-bold transition flex items-center gap-1.5 border shadow-xs active:scale-95 cursor-pointer {open
      ? 'bg-white/12 border-white/25 text-white'
      : 'bg-[#1e2029] hover:bg-[#2b2d31] border-white/10 text-zinc-200 hover:text-white'}"
    title="Buka riwayat input skor admin dan sinyal mouse stick juri"
  >
    <svg class="w-3.5 h-3.5 text-zinc-300 shrink-0" fill="none" stroke="currentColor" viewBox="0 0 24 24" aria-hidden="true">
      <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M12 8v4l3 3m6-3a9 9 0 11-18 0 9 9 0 0118 0z" />
    </svg>
    <span>Riwayat</span>
    <span
      class="px-1.5 py-0.5 rounded bg-white/10 text-[10px] font-black tabular-nums leading-none {totalCount > 0 ? 'text-white' : 'text-zinc-400'}"
    >
      {totalCount}
    </span>
    <svg
      class="w-3 h-3 text-zinc-400 transition-transform duration-150 {open ? 'rotate-180 text-white' : ''}"
      fill="none"
      stroke="currentColor"
      viewBox="0 0 24 24"
      aria-hidden="true"
    >
      <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2.2" d="M19 9l-7 7-7-7" />
    </svg>
  </button>

  {#if open}
    <!-- Transparent click-outside layer -->
    <button
      type="button"
      class="fixed inset-0 z-[90] cursor-default bg-transparent"
      onclick={() => (open = false)}
      aria-label="Tutup dropdown riwayat"
      tabindex="-1"
    ></button>

    <div
      class="fixed z-[100] flex flex-col rounded-xl bg-[#14161b] border border-white/15 shadow-2xl shadow-black/70 overflow-hidden font-mono"
      style={panelStyle}
      role="dialog"
      aria-label="Riwayat Scoring"
    >
      <!-- Header -->
      <div class="flex items-center justify-between px-3.5 py-2.5 bg-[#181a20] border-b border-white/10 shrink-0">
        <div class="flex items-center gap-2 min-w-0">
          <svg class="w-4 h-4 text-zinc-300 shrink-0" fill="none" stroke="currentColor" viewBox="0 0 24 24" aria-hidden="true">
            <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M9 5H7a2 2 0 00-2 2v12a2 2 0 002 2h10a2 2 0 002-2V7a2 2 0 00-2-2h-2M9 5a2 2 0 002 2h2a2 2 0 002-2M9 5a2 2 0 012-2h2a2 2 0 012 2" />
          </svg>
          <span class="text-xs font-black uppercase tracking-wider text-white">Riwayat Scoring</span>
        </div>
        <button
          type="button"
          onclick={() => (open = false)}
          class="w-6 h-6 rounded-md bg-white/[0.06] hover:bg-white/15 text-zinc-400 hover:text-white flex items-center justify-center transition cursor-pointer"
          aria-label="Tutup riwayat"
        >
          <svg class="w-3.5 h-3.5" fill="none" stroke="currentColor" viewBox="0 0 24 24">
            <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2.2" d="M6 18L18 6M6 6l12 12" />
          </svg>
        </button>
      </div>

      <!-- Segmented Tabs -->
      <div class="p-2.5 bg-[#111216] border-b border-white/10 shrink-0">
        <div class="grid grid-cols-2 gap-1.5 p-1 rounded-lg bg-[#0d0f12] border border-white/[0.08]">
          <button
            type="button"
            onclick={() => (activeTab = "admin")}
            class="h-8 px-2.5 rounded-md text-[11px] font-bold transition flex items-center justify-center gap-1.5 cursor-pointer {activeTab === 'admin'
              ? 'bg-[#22252e] text-white border border-white/15 shadow-xs'
              : 'text-zinc-400 hover:text-zinc-200 border border-transparent'}"
          >
            <span>Input Admin</span>
            <span
              class="px-1.5 py-0.5 rounded text-[10px] font-black tabular-nums leading-none {activeTab === 'admin'
                ? 'bg-white/15 text-white'
                : 'bg-white/[0.06] text-zinc-400'}"
            >
              {adminHistory.length}
            </span>
          </button>
          <button
            type="button"
            onclick={() => (activeTab = "stick")}
            class="h-8 px-2.5 rounded-md text-[11px] font-bold transition flex items-center justify-center gap-1.5 cursor-pointer {activeTab === 'stick'
              ? 'bg-[#22252e] text-white border border-white/15 shadow-xs'
              : 'text-zinc-400 hover:text-zinc-200 border border-transparent'}"
          >
            <span>Mouse Stick</span>
            <span
              class="px-1.5 py-0.5 rounded text-[10px] font-black tabular-nums leading-none {activeTab === 'stick'
                ? 'bg-white/15 text-white'
                : 'bg-white/[0.06] text-zinc-400'}"
            >
              {stickHistory.length}
            </span>
          </button>
        </div>
      </div>

      <!-- Tab Content -->
      {#if activeTab === "admin"}
        <div class="flex items-center justify-between px-3.5 py-2 bg-[#14161b] border-b border-white/[0.07] text-[10px] text-zinc-400 shrink-0">
          <span>{adminHistory.length} catatan input admin partai ini</span>
          {#if onClearAdminHistory}
            <button
              type="button"
              onclick={onClearAdminHistory}
              disabled={adminHistory.length === 0}
              class="px-2 py-0.5 rounded border text-[10px] font-bold transition {adminHistory.length > 0
                ? 'bg-[#1e2029] hover:bg-rose-600/20 border-white/10 hover:border-rose-500/40 text-zinc-300 hover:text-rose-200 cursor-pointer'
                : 'bg-transparent border-white/5 text-zinc-600 cursor-not-allowed'}"
            >
              Bersihkan
            </button>
          {/if}
        </div>

        <div class="flex-1 min-h-0 max-h-[360px] overflow-y-auto">
          {#if adminHistory.length === 0}
            <div class="px-4 py-10 text-center">
              <div class="text-xs font-bold text-zinc-400">Belum ada input skor admin</div>
              <div class="text-[11px] text-zinc-500 mt-1">
                Setiap poin, penalti, senshu, VR, nilai juri, atau keputusan pemenang akan tercatat otomatis di sini.
              </div>
            </div>
          {:else}
            <table class="w-full text-[11px] border-collapse">
              <thead class="sticky top-0 bg-[#181a20] text-[10px] uppercase tracking-wider text-zinc-500 z-10 border-b border-white/10">
                <tr>
                  <th class="py-1.5 px-3 text-left font-bold">Waktu</th>
                  <th class="py-1.5 px-2 text-left font-bold">Sudut</th>
                  <th class="py-1.5 px-2 text-left font-bold">Aksi</th>
                  <th class="py-1.5 px-3 text-right font-bold">Skor</th>
                </tr>
              </thead>
              <tbody class="divide-y divide-white/[0.06]">
                {#each adminHistory as row (row.id)}
                  {@const badge = sideBadge(row.side)}
                  <tr class="hover:bg-white/[0.03] transition-colors">
                    <td class="py-2 px-3 whitespace-nowrap align-middle">
                      <div class="text-zinc-200 font-bold tabular-nums leading-tight">{row.matchClock}</div>
                      <div class="text-[9px] text-zinc-500 tabular-nums leading-tight mt-0.5">{row.wallTime}</div>
                    </td>
                    <td class="py-2 px-2 whitespace-nowrap align-middle">
                      <span class="inline-block px-1.5 py-0.5 rounded border text-[9px] font-black leading-none {badge.cls}">
                        {badge.label}
                      </span>
                    </td>
                    <td class="py-2 px-2 text-zinc-100 font-semibold align-middle leading-snug">
                      {row.action}
                    </td>
                    <td class="py-2 px-3 text-right text-zinc-300 font-bold tabular-nums whitespace-nowrap align-middle">
                      {row.snapshot}
                    </td>
                  </tr>
                {/each}
              </tbody>
            </table>
          {/if}
        </div>
      {:else}
        <div class="flex items-center justify-between px-3.5 py-2 bg-[#14161b] border-b border-white/[0.07] text-[10px] text-zinc-400 shrink-0">
          <span>{stickHistory.length} sinyal stick juri tersimpan</span>
          {#if isKata}
            <span class="px-1.5 py-0.5 rounded bg-white/[0.06] border border-white/10 text-zinc-400 font-bold">
              Khusus Kumite
            </span>
          {:else if mouseMode}
            <span class="px-1.5 py-0.5 rounded bg-emerald-500/15 border border-emerald-500/35 text-emerald-300 font-bold">
              Mode Mouse Aktif
            </span>
          {:else}
            <span class="px-1.5 py-0.5 rounded bg-white/[0.06] border border-white/10 text-zinc-400 font-bold">
              Mode Mouse Nonaktif
            </span>
          {/if}
        </div>

        <div class="flex-1 min-h-0 max-h-[360px] overflow-y-auto">
          {#if stickHistory.length === 0}
            <div class="px-4 py-10 text-center">
              <div class="text-xs font-bold text-zinc-400">Belum ada sinyal mouse stick</div>
              <div class="text-[11px] text-zinc-500 mt-1">
                {#if isKata}
                  Sinyal stick juri hanya digunakan pada pertandingan Kumite.
                {:else if !mouseMode}
                  Aktifkan Mode Mouse Juri lewat tombol ⚙️ di bawah timer untuk merekam input stick juri.
                {:else}
                  Semua sinyal stick juri (termasuk 1 juri, YAME, HANTEI, dan Uji Stick) akan tampil di sini.
                {/if}
              </div>
            </div>
          {:else}
            <table class="w-full text-[11px] border-collapse">
              <thead class="sticky top-0 bg-[#181a20] text-[10px] uppercase tracking-wider text-zinc-500 z-10 border-b border-white/10">
                <tr>
                  <th class="py-1.5 px-2.5 text-left font-bold">Waktu</th>
                  <th class="py-1.5 px-1.5 text-center font-bold">J1</th>
                  <th class="py-1.5 px-1.5 text-center font-bold">J2</th>
                  <th class="py-1.5 px-1.5 text-center font-bold">J3</th>
                  <th class="py-1.5 px-1.5 text-center font-bold">J4</th>
                  <th class="py-1.5 px-2.5 text-right font-bold">Hasil</th>
                </tr>
              </thead>
              <tbody class="divide-y divide-white/[0.06]">
                {#each stickHistory as row (row.uid ?? `${row.mode ?? 'm'}-${row.incidentId}-${row.time}`)}
                  {@const badge = modeBadge(row.mode)}
                  <tr class="hover:bg-white/[0.03] transition-colors">
                    <td class="py-2 px-2.5 text-zinc-200 whitespace-nowrap align-middle" title={row.wallTime ? `Jam ${row.wallTime}` : ""}>
                      <div class="font-bold tabular-nums leading-tight">{row.time}</div>
                      <div class="flex items-center gap-1 mt-0.5">
                        {#if row.wallTime}
                          <span class="text-[9px] text-zinc-500 tabular-nums leading-none">{row.wallTime}</span>
                        {/if}
                        {#if badge}
                          <span class="inline-block px-1 py-0 rounded border text-[8px] font-black leading-tight {badge.cls}">{badge.text}</span>
                        {/if}
                      </div>
                    </td>
                    {#each row.votes as v}
                      <td class="py-2 px-1.5 text-center whitespace-nowrap align-middle {v ? (v.side === 'aka' ? 'text-red-300 font-bold' : 'text-blue-300 font-bold') : 'text-zinc-600'}">
                        {voteLabel(v, !!row.isHantei)}
                      </td>
                    {/each}
                    <td
                      class="py-2 px-2.5 text-right font-black whitespace-nowrap align-middle {row.tone === 'aka'
                        ? 'text-red-300'
                        : row.tone === 'ao'
                          ? 'text-blue-300'
                          : row.tone === 'seri'
                            ? 'text-amber-300'
                            : 'text-zinc-400'}"
                    >
                      {row.result}
                    </td>
                  </tr>
                {/each}
              </tbody>
            </table>
          {/if}
        </div>
      {/if}
    </div>
  {/if}
</div>
