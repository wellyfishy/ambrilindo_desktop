<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import { SECONDARY } from "./ListPage.svelte";

  interface Props {
    title: string;
    /** What the files must look like. */
    hint?: string;
    pick: string;
    accept: string;
    /** More than one file, and whole folders. */
    many?: boolean;
    /** One slim row, once there are files. */
    slim?: boolean;
    disabled?: boolean;
    onfiles: (files: File[]) => void;
  }

  let { title, hint = "", pick, accept, many = false, slim = false, disabled = false, onfiles }: Props = $props();

  let over = $state(false);

  /** The dropped files, also those inside dropped folders. */
  async function dropped(data: DataTransfer): Promise<File[]> {
    const entries = [...data.items].map((i) => i.webkitGetAsEntry?.()).filter((e): e is FileSystemEntry => !!e);
    if (!many || entries.length === 0) return [...data.files];
    const files: File[] = [];
    async function walk(entry: FileSystemEntry) {
      if (entry.isFile) files.push(await new Promise<File>((ok, no) => (entry as FileSystemFileEntry).file(ok, no)));
      if (!entry.isDirectory) return;
      const reader = (entry as FileSystemDirectoryEntry).createReader();
      // A folder is read in parts.
      for (;;) {
        const part = await new Promise<FileSystemEntry[]>((ok, no) => reader.readEntries(ok, no));
        if (part.length === 0) return;
        for (const child of part) await walk(child);
      }
    }
    for (const entry of entries) await walk(entry);
    return files;
  }

  function chosen(e: Event & { currentTarget: HTMLInputElement }) {
    const files = [...(e.currentTarget.files ?? [])];
    e.currentTarget.value = "";
    if (files.length > 0) onfiles(files);
  }
</script>

<div
  role="region"
  aria-label={title}
  class="rounded-2xl border-2 border-dashed flex items-center justify-center gap-x-5 gap-y-3 transition-colors {slim ? 'px-4 py-3 flex-wrap' : 'px-6 py-10 flex-col text-center'} {over ? 'border-white/80 bg-white/[0.08]' : 'border-white/20'}"
  ondragover={(e) => {
    e.preventDefault();
    over = !disabled;
  }}
  ondragleave={(e) => {
    if (!e.currentTarget.contains(e.relatedTarget as Node | null)) over = false;
  }}
  ondrop={async (e) => {
    e.preventDefault();
    over = false;
    if (disabled || !e.dataTransfer) return;
    const files = await dropped(e.dataTransfer);
    if (files.length > 0) onfiles(files);
  }}
>
  <div class={slim ? "mr-auto" : ""}>
    <p class="font-bold text-white {slim ? 'text-sm' : 'text-base'}">{title}</p>
    {#if hint && !slim}<p class="mt-1.5 text-sm text-zinc-300">{hint}</p>{/if}
  </div>
  <div class="flex flex-wrap justify-center gap-2 {disabled ? 'opacity-40 pointer-events-none' : ''}">
    <label class="{SECONDARY} focus-within:ring-2 focus-within:ring-white/40">
      {pick}
      <input data-first type="file" {accept} multiple={many} {disabled} onchange={chosen} class="sr-only" />
    </label>
    {#if many}
      <label class="{SECONDARY} focus-within:ring-2 focus-within:ring-white/40">
        {t("Pilih folder")}
        <input type="file" multiple webkitdirectory {disabled} onchange={chosen} class="sr-only" />
      </label>
    {/if}
  </div>
</div>
