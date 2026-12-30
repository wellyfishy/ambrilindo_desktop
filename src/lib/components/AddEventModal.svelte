<script lang="ts">
  import { slide } from "svelte/transition";
  import { hostWords } from "$lib/host_words";
  import { language, t } from "$lib/i18n.svelte";
  import { dim, glideHeight, growIn, growOut, isCalm, retype, swapIn, swapOut } from "$lib/motion";
  import type { DemoEventPreset } from "$lib/types";

  const DEFAULT_DEMO_NAME = t("KEJUARAAN KARATE DEMO AMBRILINDO 2026", "AMBRILINDO DEMO KARATE CHAMPIONSHIP 2026");
  const TATAMI_PRESETS = [0, 1, 2, 3, 4, 6, 8];
  // Read once: the language is only changed on the landing page, while no dialog is open.
  const PARTS = [t("Atlet", "Athletes"), t("Bagan", "Brackets"), t("Jadwal", "Schedule"), t("Hasil", "Results")];
  const PRESETS: { id: DemoEventPreset; title: string; has: string[] }[] = [
    { id: "ready", title: t("Siap pakai", "Ready to use"), has: PARTS },
    { id: "raw", title: t("Belum drawing", "Not drawn yet"), has: PARTS.slice(0, 1) },
  ];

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
  let nameField = $state<HTMLInputElement | null>(null);
  let codeField = $state<HTMLInputElement | null>(null);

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
    // Only fields whose text (or example) changed with the tab.
    const from = next === "demo" ? 1 : -1;
    if (!namaEvent || namaEvent === DEFAULT_DEMO_NAME) retype(nameField, from);
    if (!kodeEvent) retype(codeField, from);
  }

  async function handleSubmit() {
    if (isSubmitting) return;
    errorMessage = "";
    const trimmedNama = namaEvent.trim();
    if (!trimmedNama) {
      errorMessage = t("Nama event / kejuaraan wajib diisi.", "Enter the name of the event.");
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
        errorMessage = hostWords(err);
      }
    } catch (e: any) {
      errorMessage = hostWords(typeof e === "string" ? e : e?.message || t("Gagal membuat event.", "The event could not be created."));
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
<div in:dim|global out:dim|global
  class="fixed inset-0 bg-black/80 backdrop-blur-sm z-50 flex items-center justify-center p-4 select-none font-sans"
  onmousedown={(e) => {
    if (e.target === e.currentTarget && !isSubmitting) onClose();
  }}
>
  <div in:growIn|global out:growOut|global
    role="dialog"
    aria-modal="true"
    aria-labelledby="add-event-modal-title"
    class="grows bg-[#181a20] border border-white/[0.12] rounded-2xl max-w-lg w-full max-h-full overflow-y-auto p-6 shadow-2xl space-y-5"
  >
    <!-- Header -->
    <div class="flex items-center justify-between border-b border-white/[0.08] pb-3">
      <div class="flex items-center space-x-2">
        <div class="w-7 h-7 rounded-lg bg-white/[0.06] border border-white/[0.1] flex items-center justify-center text-zinc-300">
          <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true">
            <path stroke-linecap="round" stroke-linejoin="round" d="M12 4.5v15m7.5-7.5h-15" />
          </svg>
        </div>
        <h3 id="add-event-modal-title" class="text-lg font-black text-white tracking-tight">{t("Tambah event baru", "Add a new event")}</h3>
      </div>
      <button
        type="button"
        onclick={onClose}
        disabled={isSubmitting}
        class="w-11 h-11 -my-2 -mr-2 rounded-xl text-zinc-400 hover:text-white hover:bg-white/[0.06] transition flex items-center justify-center disabled:opacity-40 cursor-pointer"
        aria-label={t("Tutup", "Close")}
      >
        <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true">
          <path stroke-linecap="round" stroke-linejoin="round" d="M6 18L18 6M6 6l12 12" />
        </svg>
      </button>
    </div>

    <!-- Mode Switcher -->
    <div class="relative grid grid-cols-2 p-1 rounded-xl bg-[#111215] border border-white/[0.08]">
      <span class="glide {mode}" aria-hidden="true"></span>
      <button
        type="button"
        disabled={isSubmitting}
        onclick={() => switchMode("empty")}
        class="relative h-11 rounded-lg text-sm font-bold transition cursor-pointer {mode === 'empty'
          ? 'text-black'
          : 'text-zinc-400 hover:text-white'}"
      >
        {t("Event Kosong", "Empty event")}
      </button>
      <button
        type="button"
        disabled={isSubmitting}
        onclick={() => switchMode("demo")}
        class="relative h-11 rounded-lg text-sm font-bold transition cursor-pointer {mode === 'demo'
          ? 'text-black'
          : 'text-zinc-400 hover:text-white'}"
      >
        {t("Event Demo", "Demo event")}
      </button>
    </div>

    <!-- Error Banner -->
    {#if errorMessage}
      <div transition:slide={{ duration: isCalm() ? 0 : 220 }} role="alert" class="p-3 bg-rose-500/10 border border-rose-500/25 text-rose-300 text-sm rounded-xl leading-relaxed select-text">
        {errorMessage}
      </div>
    {/if}

    <!-- Form Fields -->
    <form onsubmit={(e) => { e.preventDefault(); handleSubmit(); }} class="space-y-4">
      <div class="space-y-1.5">
        <label for="event-name-input" class="text-sm font-bold text-zinc-300 block">
          {t("Nama Event / Kejuaraan", "Event name")} <span class="text-rose-400">*</span>
        </label>
        <input
          use:focusOnMount
          bind:this={nameField}
          id="event-name-input"
          type="text"
          bind:value={namaEvent}
          oninput={() => (errorMessage = "")}
          placeholder={mode === "demo" ? DEFAULT_DEMO_NAME : t("Contoh: AMBRILINDO OPEN 2026", "Example: AMBRILINDO OPEN 2026")}
          class="w-full bg-[#111215] border border-white/[0.1] text-white text-sm px-3.5 h-11 rounded-xl outline-none focus:border-white transition select-text"
          required
        />
      </div>

      <div class="space-y-1.5">
        <label for="event-code-input" class="text-sm font-bold text-zinc-300 block">
          {t("Kode Event (Opsional)", "Event code (optional)")}
        </label>
        <input
          id="event-code-input"
          bind:this={codeField}
          type="text"
          bind:value={kodeEvent}
          oninput={() => (errorMessage = "")}
          placeholder={mode === "demo" ? t("Dibuat otomatis: DEMO-…", "Made automatically: DEMO-…") : t("Dibuat otomatis kalau dikosongkan", "Made automatically if left empty")}
          class="w-full bg-[#111215] border border-white/[0.1] text-white text-sm px-3.5 h-11 rounded-xl outline-none focus:border-white transition uppercase placeholder:normal-case select-text"
        />
      </div>

      <div class="swap" use:glideHeight={mode}>
        {#if mode === "empty"}
          <div in:swapIn={{ from: -1 }} out:swapOut={{ to: -1 }} class="space-y-2">
            <span class="text-sm font-bold text-zinc-300 block">{t("Jumlah tatami", "Number of tatami")}</span>
            <div class="relative grid grid-cols-7 gap-2" role="radiogroup" aria-label={t("Jumlah tatami", "Number of tatami")}>
              <span class="chosen tatami" style:--at={TATAMI_PRESETS.indexOf(initialTatamis)} aria-hidden="true"></span>
              {#each TATAMI_PRESETS as count (count)}
                {@const selected = initialTatamis === count}
                <button
                  type="button"
                  role="radio"
                  aria-checked={selected}
                  disabled={isSubmitting}
                  onclick={() => (initialTatamis = count)}
                  class="relative h-11 rounded-xl text-base font-bold tabular-nums border transition cursor-pointer disabled:opacity-40 {selected
                    ? 'text-black border-transparent'
                    : 'text-zinc-300 border-white/[0.1] hover:border-white/40 hover:text-white'}"
                >
                  {count}
                </button>
              {/each}
            </div>
          </div>
        {/if}

        {#if mode === "demo"}
          <div in:swapIn={{ from: 1 }} out:swapOut={{ to: 1 }} class="space-y-2">
            <span class="text-sm font-bold text-zinc-300 block">{t("Isi contoh", "Sample data")}</span>
            <div class="relative grid auto-rows-fr gap-2" role="radiogroup" aria-label={t("Isi contoh", "Sample data")}>
              <span class="chosen preset" style:--at={PRESETS.findIndex((p) => p.id === preset)} aria-hidden="true"></span>
              {#each PRESETS as p (p.id)}
                {@const selected = preset === p.id}
                <button
                  type="button"
                  role="radio"
                  aria-checked={selected}
                  aria-label="{p.title}: {p.has.join(', ')}"
                  disabled={isSubmitting}
                  onclick={() => (preset = p.id)}
                  class="relative w-full text-left px-4 py-3 rounded-xl border border-white/[0.1] hover:border-white/40 transition cursor-pointer space-y-2 {selected ? 'text-white' : 'text-zinc-300'}"
                >
                  <span class="block text-base font-bold">{p.title}</span>
                  <span class="flex gap-1.5">
                    {#each PARTS as part (part)}
                      <span class="h-7 px-2.5 rounded-lg text-sm font-semibold flex items-center gap-1.5 {p.has.includes(part) ? 'bg-emerald-500/15 text-emerald-300' : 'text-zinc-400 line-through'}">
                        {#if p.has.includes(part)}
                          <svg class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="3" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M5 13l4 4L19 7" /></svg>
                        {/if}
                        {part}
                      </span>
                    {/each}
                  </span>
                </button>
              {/each}
            </div>
          </div>
        {/if}
      </div>

      <!-- Action Buttons -->
      <div class="flex items-center justify-end space-x-2 pt-3 border-t border-white/[0.08]">
        <button
          type="button"
          onclick={onClose}
          disabled={isSubmitting}
          class="h-11 px-5 bg-white/[0.04] hover:bg-white/[0.08] text-zinc-300 border border-white/[0.1] font-semibold text-sm rounded-xl transition cursor-pointer disabled:opacity-40"
        >
          {t("Batal", "Cancel")}
        </button>
        <button
          type="submit"
          disabled={isSubmitting}
          class="{isSubmitting ? 'working' : ''} h-11 px-5 bg-white hover:bg-zinc-200 text-black font-bold text-sm rounded-xl shadow-md transition flex items-center cursor-pointer"
        >
          {#if isSubmitting}
            <span>{mode === "demo" ? t("Membuat Event Demo...", "Creating demo event…") : t("Menyimpan...", "Saving…")}</span>
          {:else}
            {t("Buat Event", "Create")}<span class="extra" class:open={mode === "demo"} aria-hidden={mode !== "demo"}><span>&nbsp;{t("Demo", "demo")}</span></span>{#if language() === "en"}&nbsp;event{/if}
          {/if}
        </button>
      </div>
    </form>
  </div>
</div>

<style>
  /* The white pill glides to the chosen tab: the leading edge first, the trailing edge after it. */
  .glide {
    position: absolute;
    top: 4px;
    bottom: 4px;
    left: 4px;
    right: 50%;
    border-radius: 0.5rem;
    background: #fff;
    transition:
      left 180ms cubic-bezier(0.22, 1, 0.36, 1),
      right 340ms cubic-bezier(0.22, 1, 0.36, 1);
  }
  .glide.demo {
    left: 50%;
    right: 4px;
    transition:
      left 340ms cubic-bezier(0.22, 1, 0.36, 1),
      right 180ms cubic-bezier(0.22, 1, 0.36, 1);
  }
  /* The chosen option: one white mark that moves, instead of one going out and another on. */
  .chosen {
    position: absolute;
    border-radius: 0.75rem;
    transition: transform 300ms cubic-bezier(0.3, 1.4, 0.5, 1);
  }
  .chosen.tatami {
    top: 0;
    bottom: 0;
    left: 0;
    width: calc((100% - 6 * 0.5rem) / 7);
    background: #fff;
    transform: translateX(calc(var(--at) * (100% + 0.5rem)));
  }
  .chosen.preset {
    left: 0;
    right: 0;
    top: 0;
    height: calc((100% - 0.5rem) / 2);
    background: rgb(255 255 255 / 0.08);
    box-shadow: inset 0 0 0 2px #fff;
    transform: translateY(calc(var(--at) * (100% + 0.5rem)));
  }
  /* "Demo" slides out of the button, which widens with it. */
  .extra {
    display: inline-grid;
    grid-template-columns: 0fr;
    opacity: 0;
    transition:
      grid-template-columns 300ms cubic-bezier(0.3, 1.3, 0.5, 1),
      opacity 200ms;
  }
  .extra.open {
    grid-template-columns: 1fr;
    opacity: 1;
  }
  .extra > span {
    overflow: hidden;
    white-space: nowrap;
  }
  @media (prefers-reduced-motion: reduce) {
    .chosen,
    .extra,
    .glide {
      transition: none !important;
    }
  }
</style>
