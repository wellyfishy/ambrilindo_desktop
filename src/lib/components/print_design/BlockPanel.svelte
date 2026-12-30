<!-- Look of a list, the roster or the brackets. What it says comes from the tournament. -->
<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import ColorPick from "$lib/components/print_design/ColorPick.svelte";
  import Icon from "$lib/components/print_design/Icon.svelte";
  import Slide from "$lib/components/print_design/Slide.svelte";
  import Tick from "$lib/components/Tick.svelte";
  import { FIELD, LABEL } from "$lib/components/Dialog.svelte";
  import { colorsIn, inkOn, mix } from "$lib/print_design/colors";
  import type { DesignStore } from "$lib/print_design/store.svelte";
  import type { BlockStyle, DataElement, PageKind } from "$lib/print_design/types";

  let { store, logo = [], onback }: { store: DesignStore; logo?: string[]; onback: () => void } = $props();
  let kind = $derived(store.activePage?.kind as PageKind | undefined);
  let el = $derived(store.here.find((e): e is DataElement => e.type === "data"));
  let s = $derived<BlockStyle>(el?.style ?? {});
  let used = $derived(colorsIn(store.design));
  const set = (patch: BlockStyle, key = "") => el && store.update((e) => (e.type === "data" ? { ...e, style: { ...e.style, ...patch } } : e), key, [el.id]);

  let medals = $derived(kind === "klasemen-kontingen" || kind === "klasemen-perguruan");
  let WORDS = $derived<[string, string][]>(
    medals
      ? [["judul", t("Judul tabel")], ["rank", t("Rank")], ["nama", kind === "klasemen-perguruan" ? t("Perguruan", { ctx: "satu" }) : t("Kontingen", { ctx: "satu" })], ["emas", t("Emas")], ["perak", t("Perak")], ["perunggu", t("Perunggu")], ["total", t("Total")], ["jumlah", t("Total Keseluruhan")]]
      : [],
  );
  let PARTS = $derived<[string, string][]>(
    medals ? [["logo", t("Logo")]] : kind === "juara" ? [["logo", t("Logo")], ["asal", t("Nama kontingen")]] : kind === "roster" ? [["catatan", t("Catatan di bawah")]] : [],
  );
  const word = (key: string, value: string) => {
    const words = { ...s.words, [key]: value };
    if (!value.trim()) delete words[key];
    set({ words }, `word-${key}`);
  };
  const part = (key: string) => set({ hide: s.hide?.includes(key) ? s.hide.filter((k) => k !== key) : [...(s.hide ?? []), key] });
  const scheme = (c: string): BlockStyle => ({ head: c, headText: inkOn(c), soft: mix(c, "#ffffff", 0.92), win: mix(c, "#ffffff", 0.78) });
  let SCHEMES = $derived([...new Set([...logo.slice(0, 3), "#b91c1c", "#1d4ed8", "#15803d", "#7c3aed", "#c2410c", "#0f766e"])].slice(0, 7));
  let touched = $derived(!!el?.style && Object.keys(el.style).length > 0);
</script>

<button type="button" onclick={onback} class="h-9 -ml-1.5 mb-2 px-2 rounded-lg flex items-center gap-1.5 text-sm font-semibold text-zinc-200 hover:bg-white/[0.08] cursor-pointer"><span class="rotate-90"><Icon name="down" size={16} /></span>{t("Kembali")}</button>
{#if el}
  <h3 class="panel-title !mt-0">{t("Warna")}</h3>
  <div class="grid grid-cols-4 gap-2" role="group" aria-label={t("Pilihan warna")}>
    <button type="button" class="scheme" aria-label={t("Warna bawaan")} title={t("Bawaan")} aria-pressed={!s.head} onclick={() => set({ head: undefined, headText: undefined, soft: undefined, win: undefined, ink: undefined })}><span style="background: #0f172a;"></span><span style="background: #fff;"></span><span style="background: #f1f5f9;"></span></button>
    {#each SCHEMES as c (c)}
      {@const x = scheme(c)}
      <button type="button" class="scheme" aria-label={t("Warna {color}", { color: c })} aria-pressed={s.head === c} onclick={() => set(x)}><span style="background: {c};"></span><span style="background: #fff;"></span><span style="background: {x.soft};"></span></button>
    {/each}
  </div>
  <div class="mt-3 space-y-1.5">
    <ColorPick wide label={t("Kepala dan garis")} value={s.head ?? (kind === "roster" ? "#f1f5f9" : "#0f172a")} {used} {logo} onpick={(c) => c && set({ head: c, headText: inkOn(c) }, "head")} />
    {#if kind !== "bracket" && kind !== "roster"}
      <ColorPick wide label={t("Nama")} value={s.ink ?? "#0f172a"} {used} {logo} onpick={(c) => set({ ink: c }, "ink")} />
      <ColorPick wide label={medals ? t("Baris selang-seling") : t("Kotak", { ctx: "bentuk" })} none={t("Bawaan")} value={s.soft} {used} {logo} onpick={(c) => set({ soft: c }, "soft")} />
    {/if}
    {#if kind === "bracket"}<ColorPick wide label={t("Pemenang")} value={s.win ?? "#fef3c7"} {used} {logo} onpick={(c) => set({ win: c }, "win")} />{/if}
  </div>

  {#if kind !== "bracket"}
    <h3 class="panel-title">{t("Ukuran isi")}</h3>
    <Slide label={t("Besar tulisan")} min={60} max={160} step={5} unit="%" value={Math.round((s.scale ?? 1) * 100)} oninput={(v) => set({ scale: v === 100 ? undefined : v / 100 }, "scale")} />
  {/if}
  {#if kind === "juara"}
    <h3 class="panel-title">{t("Kotak per baris")}</h3>
    <div class="grid grid-cols-3 gap-2">{#each [1, 2, 3] as n}<button type="button" class="chip" aria-pressed={(s.cols ?? 2) === n} onclick={() => set({ cols: n === 2 ? undefined : n })}>{n}</button>{/each}</div>
  {/if}
  {#if PARTS.length}
    <h3 class="panel-title">{t("Tampilkan")}</h3>
    <div class="-mx-2">
      {#each PARTS as [key, label] (key)}
        <button type="button" role="checkbox" aria-checked={!s.hide?.includes(key)} onclick={() => part(key)} class="w-full min-h-10 px-2 rounded-lg flex items-center gap-3 text-left text-sm font-semibold cursor-pointer hover:bg-white/[0.06]"><Tick on={!s.hide?.includes(key)} />{label}</button>
      {/each}
    </div>
  {/if}
  {#if WORDS.length}
    <h3 class="panel-title">{t("Tulisan di tabel")}</h3>
    <div class="space-y-2.5">
      {#each WORDS as [key, standard] (key)}
        <label class="block"><span class={LABEL}>{standard}</span><input type="text" value={s.words?.[key] ?? ""} placeholder={standard} maxlength="60" oninput={(e) => word(key, e.currentTarget.value)} class="{FIELD} !h-10" /></label>
      {/each}
    </div>
  {:else if kind === "roster"}
    <label class="block mt-4"><span class={LABEL}>{t("Catatan sendiri")}</span><textarea rows="3" value={s.words?.catatan ?? ""} maxlength="300" oninput={(e) => word("catatan", e.currentTarget.value)} class="{FIELD} !h-auto py-2.5 resize-none leading-snug"></textarea></label>
  {/if}
  {#if touched}<button type="button" onclick={() => store.update((e) => (e.type === "data" ? { ...e, style: undefined } : e), "", [el!.id])} class="mt-5 w-full h-10 rounded-xl bg-white/[0.07] hover:bg-white/[0.13] text-sm font-semibold cursor-pointer">{t("Kembalikan tampilan bawaan")}</button>{/if}
{/if}

<style>
  .scheme {
    height: 44px;
    border-radius: 9px;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    cursor: pointer;
  }
  .scheme span {
    flex: 1;
  }
  .scheme span:first-child {
    flex: 1.4;
  }
  .scheme:hover {
    box-shadow: 0 0 0 2px rgb(255 255 255 / 0.6);
  }
  .scheme[aria-pressed="true"] {
    box-shadow: 0 0 0 3px #a78bfa;
  }
</style>
