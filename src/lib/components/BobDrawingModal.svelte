<script lang="ts">
  import { apiCall } from "$lib/api_client";
  import { detectCandidateGender } from "$lib/bagan_helpers";
  import type { BobSourceCategory, BobBaganResult, CreateBobBaganPayload } from "$lib/types";

  interface Props {
    eventId: number;
    isOpen: boolean;
    onClose: () => void;
    onSuccess: (result: BobBaganResult) => void;
  }

  let { eventId, isOpen, onClose, onSuccess }: Props = $props();

  let candidates = $state<BobSourceCategory[]>([]);
  let isLoading = $state(true);
  let isSubmitting = $state(false);
  let errorMessage = $state<string | null>(null);

  let tipeTanding = $state<"1" | "2">("2"); // "1" = Kata, "2" = Kumite
  let genderFilter = $state<"all" | "putra" | "putri">("all");
  let hasVr = $state(false);
  let namaBob = $state("BEST OF THE BEST KUMITE SENIOR PUTRA");
  let selectedBaganIds = $state<number[]>([]);
  let shuffleType = $state<"kontingen" | "perguruan">("kontingen");
  let formatType = $state<"elimination" | "round_robin">("elimination");
  let searchQuery = $state("");
  let completedOnly = $state(false);

  const DEFAULT_TITLES = new Set([
    "BEST OF THE BEST KUMITE SENIOR PUTRA",
    "BEST OF THE BEST KUMITE SENIOR PUTRI",
    "BEST OF THE BEST KATA SENIOR PUTRA",
    "BEST OF THE BEST KATA SENIOR PUTRI",
  ]);

  function syncDefaultTitle(disc: "1" | "2", gender: "all" | "putra" | "putri") {
    if (!DEFAULT_TITLES.has(namaBob.trim().toUpperCase())) return;
    const discWord = disc === "1" ? "KATA" : "KUMITE";
    const genderWord = gender === "putri" ? "PUTRI" : "PUTRA";
    namaBob = `BEST OF THE BEST ${discWord} SENIOR ${genderWord}`;
  }

  function candidateDiscipline(c: BobSourceCategory): "1" | "2" {
    if (c.tipe_tanding === "1" || c.tipe_tanding === "2") return c.tipe_tanding;
    return c.nama_bagan.toUpperCase().includes("KATA") ? "1" : "2";
  }

  let disciplineCandidates = $derived(
    candidates.filter((c) => candidateDiscipline(c) === tipeTanding)
  );

  let filteredCandidates = $derived(
    disciplineCandidates
      .filter((c) => {
        if (completedOnly && !c.is_completed) return false;
        if (genderFilter !== "all") {
          const g = detectCandidateGender(c.nama_bagan);
          if (g !== genderFilter) return false;
        }
        const q = searchQuery.toLowerCase().trim();
        if (!q) return true;
        return (
          c.nama_bagan.toLowerCase().includes(q) ||
          c.kode_bagan.toLowerCase().includes(q) ||
          (c.juara_1_nama && c.juara_1_nama.toLowerCase().includes(q)) ||
          (c.juara_1_kontingen && c.juara_1_kontingen.toLowerCase().includes(q))
        );
      })
      .sort((a, b) => Number(b.is_completed) - Number(a.is_completed))
  );

  let eligibleCount = $derived(
    filteredCandidates.filter((c) => c.is_completed).length
  );

  let selectedEligibleCandidates = $derived(
    disciplineCandidates.filter((c) => selectedBaganIds.includes(c.bagan_id) && c.is_completed)
  );

  let selectedEligibleIds = $derived(selectedEligibleCandidates.map((c) => c.bagan_id));
  let selectedEligibleCount = $derived(selectedEligibleIds.length);

  let hasMixedGenderSelection = $derived.by(() => {
    const genders = new Set(
      selectedEligibleCandidates
        .map((c) => detectCandidateGender(c.nama_bagan))
        .filter((g) => g !== "campuran")
    );
    return genders.has("putra") && genders.has("putri");
  });

  function selectDiscipline(disc: "1" | "2") {
    if (disc === tipeTanding) return;
    tipeTanding = disc;
    if (disc === "1") hasVr = false;
    syncDefaultTitle(disc, genderFilter);
    // Do NOT auto-select mixed Putra/Putri & age groups on switch
    selectedBaganIds = [];
  }

  function selectGender(g: "all" | "putra" | "putri") {
    genderFilter = g;
    syncDefaultTitle(tipeTanding, g);
  }

  async function loadCandidates() {
    isLoading = true;
    errorMessage = null;
    try {
      const res = await apiCall<BobSourceCategory[]>("get_bob_candidates", {
        eventId,
        event_id: eventId,
      });
      candidates = res;
      // Auto-pick discipline if only one has completed candidates
      const hasKumite = res.some((c) => c.is_completed && candidateDiscipline(c) === "2");
      const hasKata = res.some((c) => c.is_completed && candidateDiscipline(c) === "1");
      if (!hasKumite && hasKata) {
        tipeTanding = "1";
        syncDefaultTitle("1", genderFilter);
      }
      // Start with empty selection so operator never accidentally mixes Putra/Putri or age groups
      selectedBaganIds = [];
    } catch (err: any) {
      console.error("Gagal memuat kandidat BOB:", err);
      errorMessage = err?.message || String(err);
    } finally {
      isLoading = false;
    }
  }

  function toggleBagan(id: number, isCompleted: boolean) {
    if (!isCompleted) return;
    if (selectedBaganIds.includes(id)) {
      selectedBaganIds = selectedBaganIds.filter((x) => x !== id);
    } else {
      selectedBaganIds = [...selectedBaganIds, id];
    }
  }

  function selectAllCompleted() {
    // Strictly scoped to currently visible/filtered candidates
    const visibleCompletedIds = filteredCandidates.filter((c) => c.is_completed).map((c) => c.bagan_id);
    const merged = new Set([...selectedBaganIds, ...visibleCompletedIds]);
    selectedBaganIds = [...merged];
  }

  function clearSelection() {
    selectedBaganIds = [];
  }

  function handleWindowKeydown(e: KeyboardEvent) {
    if (e.key === "Escape" && isOpen && !isSubmitting) {
      onClose();
    }
  }

  async function handleSubmit() {
    if (!namaBob.trim()) {
      errorMessage = "Nama bagan BOB tidak boleh kosong.";
      return;
    }
    if (selectedEligibleIds.length < 2) {
      errorMessage = "Pilih minimal 2 kategori dengan Juara 1 yang telah selesai.";
      return;
    }

    isSubmitting = true;
    errorMessage = null;

    try {
      const payload: CreateBobBaganPayload = {
        event_id: eventId,
        nama_bob: namaBob.trim(),
        source_bagan_ids: selectedEligibleIds,
        shuffle_type: shuffleType,
        format_type: formatType,
        tipe_tanding: tipeTanding,
        has_vr: tipeTanding === "2" ? hasVr : false,
      };

      const result = await apiCall<BobBaganResult>("create_bob_bagan", {
        input: payload,
        ...payload,
      });

      onSuccess(result);
      onClose();
    } catch (err: any) {
      console.error("Gagal membuat bagan BOB:", err);
      errorMessage = err?.message || String(err);
    } finally {
      isSubmitting = false;
    }
  }

  $effect(() => {
    if (isOpen) {
      loadCandidates();
    }
  });
</script>

<svelte:window onkeydown={handleWindowKeydown} />

{#if isOpen}
  <!-- Backdrop -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="fixed inset-0 bg-black/80 backdrop-blur-sm z-50 flex items-center justify-center p-4 overflow-y-auto"
    onmousedown={(e) => {
      if (e.target === e.currentTarget && !isSubmitting) onClose();
    }}
  >
    <div
      role="dialog"
      aria-modal="true"
      aria-labelledby="bob-modal-title"
      class="bg-[#14161b] border border-amber-500/40 rounded-2xl w-full max-w-2xl overflow-hidden shadow-2xl flex flex-col max-h-[90vh] text-zinc-200"
    >
      <!-- Modal Header -->
      <div class="px-5 py-4 border-b border-white/[0.08] bg-[#181a20] flex items-center justify-between shrink-0">
        <div class="flex items-center space-x-3">
          <div class="w-9 h-9 rounded-xl bg-gradient-to-br from-amber-500 to-amber-600 text-slate-950 flex items-center justify-center text-lg font-black shadow-md">
            🏆
          </div>
          <div>
            <h3 id="bob-modal-title" class="text-sm font-black text-white uppercase tracking-tight">
              Drawing Bagan Best of the Best (BOB)
            </h3>
            <p class="text-[11px] text-zinc-400 font-medium">
              Himpun seluruh Juara 1 (Peraih Emas) ke dalam bagan kejuaraan bergengsi
            </p>
          </div>
        </div>

        <button
          type="button"
          onclick={onClose}
          disabled={isSubmitting}
          aria-label="Tutup"
          class="w-7 h-7 rounded-lg bg-white/[0.05] hover:bg-white/[0.1] text-zinc-400 hover:text-white flex items-center justify-center transition cursor-pointer disabled:opacity-40"
        >
          <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true">
            <path stroke-linecap="round" stroke-linejoin="round" d="M6 18L18 6M6 6l12 12" />
          </svg>
        </button>
      </div>

      <!-- Modal Body -->
      <div class="p-5 overflow-y-auto space-y-4 flex-1 scrollbar-thin">
        {#if errorMessage}
          <div class="p-3 rounded-lg bg-red-950/60 border border-red-500/50 text-red-300 text-xs flex items-center space-x-2">
            <span>⚠️</span>
            <span>{errorMessage}</span>
          </div>
        {/if}

        <!-- Judul Bagan BOB -->
        <div>
          <label for="bob-title-input" class="block text-xs font-bold text-zinc-300 mb-1.5 uppercase tracking-wide">
            Judul / Nama Bagan BOB
          </label>
          <input
            id="bob-title-input"
            type="text"
            bind:value={namaBob}
            placeholder="Contoh: BEST OF THE BEST KUMITE SENIOR PUTRA"
            class="w-full bg-[#181a20] text-white text-xs font-semibold px-3 py-2 rounded-xl border border-white/[0.1] focus:outline-none focus:border-amber-500 transition"
          />
        </div>

        <!-- Disiplin & VR Options -->
        <div class="grid grid-cols-1 sm:grid-cols-2 gap-3 items-end">
          <div>
            <span class="block text-[11px] font-bold text-zinc-400 mb-1 uppercase tracking-wide">
              Disiplin Pertandingan
            </span>
            <div class="grid grid-cols-2 gap-1.5 bg-[#181a20] p-1 rounded-xl border border-white/[0.1]">
              <button
                type="button"
                onclick={() => selectDiscipline("2")}
                class="py-1.5 rounded-lg text-xs font-bold transition {tipeTanding === '2' ? 'bg-amber-500 text-black' : 'text-zinc-400 hover:text-white'}"
              >
                Kumite
              </button>
              <button
                type="button"
                onclick={() => selectDiscipline("1")}
                class="py-1.5 rounded-lg text-xs font-bold transition {tipeTanding === '1' ? 'bg-sky-500 text-black' : 'text-zinc-400 hover:text-white'}"
              >
                Kata
              </button>
            </div>
          </div>

          {#if tipeTanding === "2"}
            <label class="flex items-center justify-between px-3 py-2 rounded-xl bg-[#181a20] border border-white/[0.1] cursor-pointer text-xs">
              <span class="font-semibold text-zinc-200">Aktifkan Video Review (VR)</span>
              <input type="checkbox" bind:checked={hasVr} class="rounded accent-amber-500" />
            </label>
          {/if}
        </div>

        <!-- Format & Shuffle Options -->
        <div class="grid grid-cols-1 sm:grid-cols-2 gap-3">
          <div>
            <label for="format-select" class="block text-[11px] font-bold text-zinc-400 mb-1 uppercase tracking-wide">
              Format Pertandingan
            </label>
            <select
              id="format-select"
              bind:value={formatType}
              class="w-full bg-[#181a20] text-white text-xs font-medium px-3 py-2 rounded-xl border border-white/[0.1] focus:outline-none focus:border-amber-500"
            >
              <option value="elimination">Sistem Gugur (Single Elimination WKF)</option>
              <option value="round_robin">Setengah Kompetisi (Round-Robin Berger)</option>
            </select>
          </div>

          <div>
            <label for="shuffle-select" class="block text-[11px] font-bold text-zinc-400 mb-1 uppercase tracking-wide">
              Pemisahan Lawan (Shuffle)
            </label>
            <select
              id="shuffle-select"
              bind:value={shuffleType}
              class="w-full bg-[#181a20] text-white text-xs font-medium px-3 py-2 rounded-xl border border-white/[0.1] focus:outline-none focus:border-amber-500"
            >
              <option value="kontingen">Berdasarkan Kontingen / Utusan</option>
              <option value="perguruan">Berdasarkan Perguruan / Aliran</option>
            </select>
          </div>
        </div>

        <!-- Source Category Picker -->
        <div>
          <div class="flex flex-wrap items-center justify-between gap-2 mb-2">
            <div>
              <span class="text-xs font-bold text-zinc-300 uppercase tracking-wide">Pilih Bagan Sumber</span>
              <span class="text-[11px] text-zinc-400 ml-1">
                ({selectedEligibleCount} dipilih · {eligibleCount} juara tampil)
              </span>
            </div>

            <div class="flex flex-wrap items-center gap-1.5 text-[10px]">
              <button
                type="button"
                onclick={() => (completedOnly = !completedOnly)}
                class="px-2 py-0.5 rounded border transition font-semibold cursor-pointer {completedOnly ? 'bg-amber-500/20 border-amber-500/50 text-amber-300' : 'bg-white/[0.06] border-transparent text-zinc-400 hover:text-white'}"
              >
                {completedOnly ? "Hanya Selesai ✓" : "Semua Status"}
              </button>
              <button
                type="button"
                onclick={selectAllCompleted}
                class="px-2 py-0.5 rounded bg-white/[0.06] hover:bg-white/[0.1] text-amber-300 font-semibold transition cursor-pointer"
                title="Pilih semua Juara 1 pada daftar yang sedang tampil"
              >
                Pilih Tampil ({eligibleCount})
              </button>
              <button
                type="button"
                onclick={clearSelection}
                class="px-2 py-0.5 rounded bg-white/[0.06] hover:bg-white/[0.1] text-zinc-400 font-semibold transition cursor-pointer"
              >
                Reset
              </button>
            </div>
          </div>

          <!-- Gender Filter Chips & Search -->
          <div class="flex flex-col sm:flex-row gap-2 mb-2">
            <div class="inline-flex items-center rounded-lg bg-[#181a20] border border-white/[0.08] p-0.5 shrink-0">
              {#each [["all", "Semua"], ["putra", "Putra"], ["putri", "Putri"]] as [val, label]}
                <button
                  type="button"
                  onclick={() => selectGender(val as "all" | "putra" | "putri")}
                  class="px-2.5 py-1 rounded-md text-[11px] font-bold transition cursor-pointer {genderFilter === val
                    ? 'bg-white text-black shadow-xs'
                    : 'text-zinc-400 hover:text-white'}"
                >
                  {label}
                </button>
              {/each}
            </div>

            <div class="relative flex-1">
              <input
                type="text"
                bind:value={searchQuery}
                placeholder="Cari kelas tanding atau nama peraih emas..."
                class="w-full bg-[#181a20] text-white text-xs px-3 py-1.5 pl-8 rounded-lg border border-white/[0.08] focus:outline-none focus:border-amber-500 placeholder-zinc-500 select-text"
              />
              <svg class="w-3.5 h-3.5 text-zinc-500 absolute left-2.5 top-1/2 -translate-y-1/2" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true">
                <path stroke-linecap="round" stroke-linejoin="round" d="M21 21l-4.35-4.35m0 0A7.5 7.5 0 104.5 4.5a7.5 7.5 0 0012.15 12.15z" />
              </svg>
            </div>
          </div>

          {#if hasMixedGenderSelection}
            <div class="mb-2 px-3 py-2 rounded-lg bg-amber-500/10 border border-amber-500/30 text-[11px] text-amber-200">
              Perhatian: Pilihan Anda mencampur kelas <strong>Putra</strong> dan <strong>Putri</strong> dalam satu bagan BOB.
            </div>
          {/if}

          <!-- Candidates List -->
          <div class="border border-white/[0.08] rounded-xl overflow-hidden bg-[#101216] max-h-56 overflow-y-auto divide-y divide-white/[0.04] scrollbar-thin">
            {#if isLoading}
              <div class="p-6 text-center text-xs text-zinc-500">
                Memuat kategori dan hasil final...
              </div>
            {:else if filteredCandidates.length === 0}
              <div class="p-6 text-center text-xs text-zinc-500">
                Tidak ada bagan yang cocok dengan pencarian.
              </div>
            {:else}
              {#each filteredCandidates as cat (cat.bagan_id)}
                {@const isSelected = selectedBaganIds.includes(cat.bagan_id)}
                {@const isCompleted = cat.is_completed}
                <div
                  role="button"
                  tabindex="0"
                  onclick={() => toggleBagan(cat.bagan_id, isCompleted)}
                  onkeydown={(e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); toggleBagan(cat.bagan_id, isCompleted); } }}
                  class="p-2.5 flex items-center justify-between gap-3 text-xs cursor-pointer select-none transition {isSelected && isCompleted ? 'bg-amber-500/10' : (!isCompleted ? 'opacity-40 cursor-not-allowed bg-black/20' : 'hover:bg-white/[0.02]')}"
                >
                  <div class="flex items-center space-x-2.5 min-w-0">
                    <input
                      type="checkbox"
                      checked={isSelected && isCompleted}
                      disabled={!isCompleted}
                      class="rounded border-zinc-700 text-amber-500 focus:ring-amber-500/30 pointer-events-none"
                    />

                    <span class="font-mono text-[10px] font-bold px-1.5 py-0.5 rounded bg-white/[0.06] text-zinc-300 shrink-0">
                      {cat.kode_bagan}
                    </span>

                    <div class="min-w-0">
                      <div class="font-bold text-white truncate text-xs">
                        {cat.nama_bagan}
                      </div>
                      {#if isCompleted}
                        <div class="text-[11px] text-amber-300 font-semibold truncate flex items-center space-x-1.5 mt-0.5">
                          <span>🥇 {cat.juara_1_nama}</span>
                          <span class="text-zinc-500">•</span>
                          <span class="text-zinc-400 font-normal">{cat.juara_1_kontingen || cat.juara_1_perguruan || '-'}</span>
                        </div>
                      {:else}
                        <div class="text-[10px] text-zinc-500 italic mt-0.5">
                          Pertandingan final belum selesai / belum ada Juara 1
                        </div>
                      {/if}
                    </div>
                  </div>

                  <div class="shrink-0">
                    {#if isCompleted}
                      <span class="px-2 py-0.5 rounded text-[9.5px] font-bold bg-amber-500/20 text-amber-300 border border-amber-500/40">
                        Emas Ada
                      </span>
                    {:else}
                      <span class="px-2 py-0.5 rounded text-[9.5px] font-medium bg-zinc-800 text-zinc-500">
                        Pending
                      </span>
                    {/if}
                  </div>
                </div>
              {/each}
            {/if}
          </div>
        </div>
      </div>

      <!-- Modal Footer -->
      <div class="px-5 py-3 border-t border-white/[0.08] bg-[#181a20] flex items-center justify-between shrink-0">
        <div class="text-xs text-zinc-400">
          <span class="font-bold text-white">{selectedEligibleCount}</span> atlet juara terpilih
        </div>

        <div class="flex items-center space-x-2">
          <button
            type="button"
            onclick={onClose}
            disabled={isSubmitting}
            class="px-3 py-1.5 text-xs font-semibold rounded-lg text-zinc-300 hover:text-white hover:bg-white/[0.05] transition"
          >
            Batal
          </button>

          <button
            type="button"
            onclick={handleSubmit}
            disabled={isSubmitting || selectedEligibleCount < 2 || !namaBob.trim()}
            class="px-4 py-1.5 text-xs font-bold rounded-lg bg-gradient-to-r from-amber-500 to-amber-600 hover:from-amber-400 hover:to-amber-500 text-slate-950 shadow-md active:scale-95 disabled:opacity-40 transition flex items-center space-x-1.5"
          >
            <span>🏆</span>
            <span>{isSubmitting ? 'Membuat Bagan...' : 'Buat Bagan BOB'}</span>
          </button>
        </div>
      </div>
    </div>
  </div>
{/if}
