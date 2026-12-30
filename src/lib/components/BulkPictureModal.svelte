<script lang="ts" module>
  export interface PictureOwner {
    id: number;
    name: string;
    hasPicture: boolean;
  }
</script>

<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  // Many pictures at once (referee photos, contingent logos): each file finds its owner by its
  // name, what is left is chosen by hand. The files on disk are never changed.
  import { onDestroy } from "svelte";
  import { SvelteMap } from "svelte/reactivity";
  import { reason } from "$lib/eventData.svelte";
  import { pop } from "$lib/motion";
  import Dialog from "./Dialog.svelte";
  import FileDrop from "./FileDrop.svelte";

  interface Props {
    title: string;
    /** "logo" or "foto". */
    picture: string;
    /** "kontingen" or "wasit". */
    owner: string;
    /** A file name that would match. */
    example: string;
    owners: PictureOwner[];
    match: (fileName: string) => { wasitId: number | null; score: number; ambiguous: boolean };
    save: (owner: PictureOwner, file: File) => Promise<void>;
    onClose: () => void;
    onDone: (saved: number) => void;
  }

  let { title, picture, owner, example, owners, match, save, onClose, onDone }: Props = $props();

  type Work = "saving" | "saved" | "failed";
  type Status = Work | "ready" | "choose" | "double" | "skipped";
  interface Item {
    key: string;
    file: File;
    url: string;
    ownerId: number | null;
    score: number;
    ambiguous: boolean;
    skipped: boolean;
    work?: Work;
    error?: string;
  }

  const IMAGE = /\.(jpe?g|png|webp|gif|bmp|avif)$/i;
  let people = $derived([...owners].sort((a, b) => a.name.localeCompare(b.name)));
  let byId = $derived(new Map(people.map((p) => [p.id, p])));
  let items = $state<Item[]>([]);
  let isSaving = $state(false);
  let nothing = $state("");

  /** Everybody gets one picture: the best match comes first, the next one for the same person is double. */
  let statuses = $derived.by(() => {
    const taken = new Set<number>();
    const result = new SvelteMap<string, Status>();
    for (const it of items) {
      if (it.work) {
        if (it.ownerId && it.work !== "failed") taken.add(it.ownerId);
        result.set(it.key, it.work);
      } else if (it.skipped) result.set(it.key, "skipped");
      else if (!it.ownerId) result.set(it.key, "choose");
      else if (taken.has(it.ownerId)) result.set(it.key, "double");
      else {
        taken.add(it.ownerId);
        result.set(it.key, "ready");
      }
    }
    return result;
  });
  const of = (status: Status) => items.filter((it) => statuses.get(it.key) === status);
  let ready = $derived(of("ready"));
  let saved = $derived(of("saved").length);
  let left = $derived(ready.length + of("saving").length);
  let without = $derived.by(() => {
    const got = new Set(items.filter((it) => ["ready", "saving", "saved"].includes(statuses.get(it.key)!)).map((it) => it.ownerId));
    return people.filter((p) => !p.hasPicture && !got.has(p.id));
  });
  let summary = $derived(
    [
      { text: t("{n} siap disimpan", { n: ready.length }), n: ready.length, tone: "text-emerald-300" },
      { text: t("{n} belum dipilih pemiliknya", { n: of("choose").length }), n: of("choose").length, tone: "text-amber-300" },
      { text: `${of("failed").length} gagal`, n: of("failed").length, tone: "text-rose-300" },
      { text: t("{n} ganda, tidak dipakai", { n: of("double").length }), n: of("double").length, tone: "text-zinc-300" },
      { text: `${saved} tersimpan`, n: saved, tone: "text-emerald-300" },
    ].filter((s) => s.n > 0),
  );

  const LABEL: Record<Status, string> = $derived({ ready: t("Siap"), choose: "", double: t("Ganda", { ctx: "gambar" }), skipped: t("Tidak dipakai"), saving: t("Menyimpan…"), saved: t("Tersimpan"), failed: t("Gagal", { ctx: "gambar" }) });

  function add(files: File[]) {
    const known = new Set(items.map((it) => it.key));
    const fresh: Item[] = [];
    for (const file of files) {
      const key = `${file.name}|${file.size}|${file.lastModified}`;
      if (known.has(key) || (!IMAGE.test(file.name) && !file.type.startsWith("image/"))) continue;
      known.add(key);
      const found = match(file.name);
      fresh.push({ key, file, url: URL.createObjectURL(file), ownerId: found.wasitId, score: found.wasitId ? found.score : 0, ambiguous: found.ambiguous, skipped: false });
    }
    nothing = fresh.length === 0 ? t("Tidak ada gambar baru di pilihan itu.") : "";
    // The best match first, so a loose one for the same person becomes the double.
    items = [...items, ...fresh].sort((a, b) => b.score - a.score);
  }

  async function saveAll() {
    isSaving = true;
    for (const it of ready) {
      const person = byId.get(it.ownerId!);
      if (!person) continue;
      it.work = "saving";
      try {
        await save(person, it.file);
        it.work = "saved";
      } catch (err) {
        it.work = "failed";
        it.error = err instanceof DOMException ? t("Gambar ini tidak bisa dibaca.") : reason(err);
      }
    }
    isSaving = false;
    if (of("failed").length === 0) onDone(saved);
  }

  onDestroy(() => {
    for (const it of items) URL.revokeObjectURL(it.url);
  });
</script>

<Dialog
  {title}
  submit={ready.length > 0 || isSaving ? t("Simpan {n} {picture}", { n: ready.length, picture }) : t("Simpan {picture}", { picture })}
  submitting={t("Menyimpan, sisa {n}…", { n: left })}
  busy={isSaving}
  disabled={ready.length === 0}
  error={nothing}
  width="max-w-5xl"
  outside={false}
  cancelLabel={saved > 0 ? t("Tutup") : t("Batal")}
  onclose={onClose}
  onsubmit={saveAll}
>
  <FileDrop title={t("Pilih {picture} atau foldernya, bisa juga diseret ke sini", { picture })} hint={t("Nama file harus sama dengan nama {owner}, contoh: {example}", { owner, example })} pick={t("Pilih {picture}", { picture })} accept="image/*" many slim={items.length > 0} disabled={isSaving} onfiles={add} />

  {#if items.length > 0}
    <p class="mt-4 flex flex-wrap gap-x-5 gap-y-1 text-sm font-semibold tabular-nums" role="status">
      {#each summary as s (s.tone + s.text.replace(/\d+/, ""))}<span class={s.tone}>{s.text}</span>{/each}
    </p>
    <div class="mt-3 grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-2.5">
      {#each items as it (it.key)}
        {@const status = statuses.get(it.key)!}
        {@const person = it.ownerId ? byId.get(it.ownerId) : undefined}
        <div in:pop class="flex gap-3 p-3 rounded-xl border bg-[#111215] {status === 'choose' ? 'border-amber-400/60' : status === 'failed' ? 'border-rose-400/60' : 'border-white/[0.08]'} {status === 'double' || status === 'skipped' ? 'opacity-55' : ''}">
          <img src={it.url} alt="" onerror={(e) => ((e.currentTarget as HTMLElement).style.visibility = "hidden")} class="w-16 h-16 rounded-lg object-contain shrink-0" />
          <div class="min-w-0 flex-1 space-y-1.5">
            <p class="text-[13px] text-zinc-400 truncate" title={it.file.name}>{it.file.name}</p>
            <select
              aria-label={t("{name} milik siapa", { name: it.file.name })}
              value={it.ownerId ?? ""}
              onchange={(e) => {
                it.ownerId = Number(e.currentTarget.value) || null;
                it.ambiguous = false;
                it.skipped = false;
                it.work = undefined;
              }}
              disabled={isSaving || status === "saved"}
              class="w-full h-9 bg-[#181a20] text-sm text-white px-2 rounded-lg border border-white/[0.12] outline-none focus:border-white cursor-pointer disabled:opacity-60"
            >
              <option value="">{t("Pilih {owner}", { owner })}</option>
              {#each people as p (p.id)}<option value={p.id}>{p.name}{p.hasPicture ? ` ${t("(sudah ada {picture})", { picture })}` : ""}</option>{/each}
            </select>
            <div class="flex items-center gap-2 text-[13px] min-h-7">
              <span class="font-semibold {status === 'ready' || status === 'saved' ? 'text-emerald-300' : status === 'failed' ? 'text-rose-300' : status === 'choose' ? 'text-amber-300' : 'text-zinc-300'}">
                {status === "choose" ? (it.ambiguous ? t("Ada beberapa yang mirip") : t("Belum dipilih")) : status === "ready" && person?.hasPicture ? t("Siap, ganti {picture} lama", { picture }) : LABEL[status]}
              </span>
              {#if !it.work && !isSaving}
                <button type="button" onclick={() => (it.skipped = !it.skipped)} class="ml-auto h-7 px-2 rounded-md font-semibold text-zinc-300 hover:text-white hover:bg-white/[0.08] transition-colors cursor-pointer">{it.skipped ? t("Pakai") : t("Jangan pakai")}</button>
              {/if}
            </div>
            {#if it.error}<p class="text-[13px] text-rose-300 break-words">{it.error}</p>{/if}
          </div>
        </div>
      {/each}
    </div>
    {#if without.length > 0}
      <p class="mt-4 text-sm text-zinc-300"><b class="text-amber-300">{t("{n} {owner} belum punya {picture}:", { n: without.length, owner, picture })}</b> {without.map((p) => p.name).join(", ")}</p>
    {/if}
  {/if}
</Dialog>
