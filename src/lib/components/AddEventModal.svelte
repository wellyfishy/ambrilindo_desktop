<script lang="ts">
  import type { DemoEventPreset } from "$lib/types";

  const DEFAULT_DEMO_NAME = "KEJUARAAN KARATE DEMO AMBRILINDO 2026";
  const TATAMI_PRESETS = [0, 1, 2, 3, 4, 6, 8];

  interface Props {
    isSubmitting: boolean;
    onConfirm: (
      namaEvent: string,
      kodeEvent?: string,
      options?: { isDemo: boolean; preset: DemoEventPreset; initialTatamis?: number }
    ) => Promise<string | void> | string | void;
    onClose: () => void;
  }

  let { isSubmitting, onConfirm, onClose }: Props = $props();

  let mode = $state<"empty" | "demo">("empty");
  let preset = $state<DemoEventPreset>("ready");
  let initialTatamis = $state<number>(2);
  let namaEvent = $state("");
  let kodeEvent = $state("");
  let errorMessage = $state("");

  function focusOnMount(node: HTMLInputElement) {
    node.focus();
  }

  function switchMode(next: "empty" | "demo") {
    if (mode === next) return;
    mode = next;
    errorMessage = "";
    if (next === "demo") {
      if (!namaEvent.trim()) {
        namaEvent = DEFAULT_DEMO_NAME;
      }
    } else if (namaEvent.trim() === DEFAULT_DEMO_NAME) {
      namaEvent = "";
    }
  }

  async function handleSubmit() {
    if (isSubmitting) return;
    errorMessage = "";
    const trimmedNama = namaEvent.trim();
    if (!trimmedNama) {
      errorMessage = "Nama event / kejuaraan wajib diisi.";
      return;
    }
    const normalizedKode = kodeEvent.trim().toUpperCase();
    try {
      const err = await onConfirm(
        trimmedNama,
        normalizedKode || undefined,
        {
          isDemo: mode === "demo",
          preset,
          initialTatamis: mode === "empty" ? initialTatamis : undefined,
        }
      );
      if (typeof err === "string" && err.trim()) {
        errorMessage = err;
      }
    } catch (e: any) {
      errorMessage = typeof e === "string" ? e : e?.message || "Gagal membuat event.";
    }
  }

  function handleKeydown(e: KeyboardEvent) {
    if (e.key === "Escape" && !isSubmitting) {
      onClose();
    }
  }
</script>

<svelte:window onkeydown={handleKeydown} />

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="fixed inset-0 bg-black/80 backdrop-blur-sm z-50 flex items-center justify-center p-4 select-none font-sans"
  onmousedown={(e) => {
    if (e.target === e.currentTarget && !isSubmitting) onClose();
  }}
>
  <div
    role="dialog"
    aria-modal="true"
    aria-labelledby="add-event-modal-title"
    class="bg-[#181a20] border border-white/[0.12] rounded-2xl max-w-md w-full p-6 shadow-2xl space-y-5 animate-in zoom-in-95 duration-150"
  >
    <!-- Header -->
    <div class="flex items-center justify-between border-b border-white/[0.08] pb-3">
      <div class="flex items-center space-x-2">
        <div class="w-7 h-7 rounded-lg bg-white/[0.06] border border-white/[0.1] flex items-center justify-center text-zinc-300">
          <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true">
            <path stroke-linecap="round" stroke-linejoin="round" d="M12 4.5v15m7.5-7.5h-15" />
          </svg>
        </div>
        <h3 id="add-event-modal-title" class="text-sm font-bold text-white uppercase tracking-wider">TAMBAH EVENT BARU</h3>
      </div>
      <button
        type="button"
        onclick={onClose}
        disabled={isSubmitting}
        class="w-7 h-7 rounded-lg text-zinc-500 hover:text-white hover:bg-white/[0.06] transition flex items-center justify-center disabled:opacity-40 cursor-pointer"
        aria-label="Tutup"
      >
        <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true">
          <path stroke-linecap="round" stroke-linejoin="round" d="M6 18L18 6M6 6l12 12" />
        </svg>
      </button>
    </div>

    <!-- Mode Switcher -->
    <div class="grid grid-cols-2 gap-1 p-1 rounded-xl bg-[#111215] border border-white/[0.08]">
      <button
        type="button"
        disabled={isSubmitting}
        onclick={() => switchMode("empty")}
        class="py-2 rounded-lg text-xs font-bold transition cursor-pointer {mode === 'empty'
          ? 'bg-white text-black shadow'
          : 'text-zinc-400 hover:text-white hover:bg-white/[0.05]'}"
      >
        Event Kosong
      </button>
      <button
        type="button"
        disabled={isSubmitting}
        onclick={() => switchMode("demo")}
        class="py-2 rounded-lg text-xs font-bold transition cursor-pointer {mode === 'demo'
          ? 'bg-white text-black shadow'
          : 'text-zinc-400 hover:text-white hover:bg-white/[0.05]'}"
      >
        Event Demo
      </button>
    </div>

    <!-- Error Banner -->
    {#if errorMessage}
      <div role="alert" class="p-3 bg-rose-500/10 border border-rose-500/25 text-rose-300 text-xs rounded-xl leading-relaxed select-text">
        {errorMessage}
      </div>
    {/if}

    <!-- Form Fields -->
    <form onsubmit={(e) => { e.preventDefault(); handleSubmit(); }} class="space-y-4">
      <div class="space-y-1.5">
        <label for="event-name-input" class="text-xs font-bold text-zinc-300 block">
          Nama Event / Kejuaraan <span class="text-rose-400">*</span>
        </label>
        <input
          use:focusOnMount
          id="event-name-input"
          type="text"
          bind:value={namaEvent}
          oninput={() => (errorMessage = "")}
          placeholder={mode === "demo" ? DEFAULT_DEMO_NAME : "Contoh: KEJUARAAN KARATE AMBRILINDO OPEN 2026"}
          class="w-full bg-[#111215] border border-white/[0.1] text-white text-xs px-3.5 py-2.5 rounded-xl outline-none focus:border-white transition select-text"
          required
        />
      </div>

      <div class="space-y-1.5">
        <label for="event-code-input" class="text-xs font-bold text-zinc-300 block">
          Kode Event (Opsional)
        </label>
        <input
          id="event-code-input"
          type="text"
          bind:value={kodeEvent}
          oninput={() => (errorMessage = "")}
          placeholder={mode === "demo" ? "Kosongkan untuk auto-generate DEMO-..." : "Contoh: EV-AMB2026 (kosongkan untuk auto-generate)"}
          class="w-full bg-[#111215] border border-white/[0.1] text-white font-mono text-xs px-3.5 py-2.5 rounded-xl outline-none focus:border-white transition uppercase select-text"
        />
      </div>

      {#if mode === "empty"}
        <div class="space-y-1.5">
          <span class="text-xs font-bold text-zinc-300 block">Jumlah Tatami Awal</span>
          <div class="grid grid-cols-7 gap-1.5" role="radiogroup" aria-label="Jumlah tatami awal">
            {#each TATAMI_PRESETS as count (count)}
              {@const selected = initialTatamis === count}
              <button
                type="button"
                role="radio"
                aria-checked={selected}
                disabled={isSubmitting}
                onclick={() => (initialTatamis = count)}
                class="h-8 rounded-lg font-mono text-xs font-bold transition cursor-pointer disabled:opacity-40 {selected
                  ? 'bg-white text-black shadow'
                  : 'bg-[#111215] text-zinc-300 border border-white/[0.08] hover:border-white/25 hover:text-white'}"
              >
                {count}
              </button>
            {/each}
          </div>
          <p class="text-[11px] text-zinc-500">
            {#if initialTatamis > 0}
              Otomatis membuat Tatami 1{initialTatamis > 1 ? `–${initialTatamis}` : ""} saat event dibuat.
            {:else}
              Tanpa tatami awal (bisa ditambahkan nanti di menu Tatami).
            {/if}
          </p>
        </div>
      {/if}

      {#if mode === "demo"}
        <div class="space-y-2 pt-1">
          <span class="text-xs font-bold text-zinc-300 block">Preset Data Demo</span>

          <button
            type="button"
            disabled={isSubmitting}
            onclick={() => (preset = "ready")}
            class="w-full text-left p-3 rounded-xl border transition cursor-pointer {preset === 'ready'
              ? 'bg-white/[0.06] border-white/40 text-white'
              : 'bg-[#111215] border-white/[0.08] text-zinc-300 hover:border-white/20'}"
          >
            <div class="flex items-center justify-between">
              <span class="text-xs font-bold">Siap Pakai (Lengkap)</span>
              <span class="text-[10px] font-mono px-1.5 py-0.5 rounded {preset === 'ready' ? 'bg-white text-black font-bold' : 'bg-white/[0.06] text-zinc-400'}">
                Rekomendasi
              </span>
            </div>
            <p class="text-[11px] text-zinc-400 mt-1 leading-relaxed">
              25 perguruan &amp; logo WebP, 26 kontingen, 4 tatami, 28 wasit, kop surat, bagan (Single, 2/4 Pool, Round Robin, Beregu, Repechage, BOB, Festival 1–5 grup), contoh hasil selesai, jadwal 2 hari, serta kategori belum drawing untuk uji undian &amp; auto-mix.
            </p>
          </button>

          <button
            type="button"
            disabled={isSubmitting}
            onclick={() => (preset = "raw")}
            class="w-full text-left p-3 rounded-xl border transition cursor-pointer {preset === 'raw'
              ? 'bg-white/[0.06] border-white/40 text-white'
              : 'bg-[#111215] border-white/[0.08] text-zinc-300 hover:border-white/20'}"
          >
            <div class="flex items-center justify-between">
              <span class="text-xs font-bold">Data Mentah (Belum Drawing)</span>
            </div>
            <p class="text-[11px] text-zinc-400 mt-1 leading-relaxed">
              Seluruh kategori, atlet, beregu, kontingen ber-logo perguruan, 4 tatami, wasit, dan kop surat — tanpa bagan dan jadwal.
            </p>
          </button>
        </div>
      {/if}

      <!-- Action Buttons -->
      <div class="flex items-center justify-end space-x-2 pt-3 border-t border-white/[0.08]">
        <button
          type="button"
          onclick={onClose}
          disabled={isSubmitting}
          class="h-9 px-4 bg-white/[0.04] hover:bg-white/[0.08] text-zinc-300 border border-white/[0.1] font-semibold text-xs rounded-xl transition cursor-pointer disabled:opacity-40"
        >
          Batal
        </button>
        <button
          type="submit"
          disabled={isSubmitting}
          class="h-9 px-5 bg-white hover:bg-zinc-200 text-black font-bold text-xs rounded-xl shadow-md transition active:scale-[0.98] disabled:opacity-50 flex items-center space-x-1.5 cursor-pointer"
        >
          {#if isSubmitting}
            <span>{mode === "demo" ? "Membuat Event Demo..." : "Menyimpan..."}</span>
          {:else}
            <span>{mode === "demo" ? "Buat Event Demo" : "Buat Event"}</span>
          {/if}
        </button>
      </div>
    </form>
  </div>
</div>
