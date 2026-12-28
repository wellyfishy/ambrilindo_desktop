<script lang="ts">
  // Referees from Excel / CSV: choose a file, look at what will change, then import.
  import { apiCall } from "$lib/api_client";
  import { reason } from "$lib/eventData.svelte";
  import { bonesOut, pop } from "$lib/motion";
  import { fileToBase64 } from "$lib/refereeSeats";
  import type { WasitImportPreview, WasitImportSummary } from "$lib/types";
  import Dialog from "./Dialog.svelte";
  import FileDrop from "./FileDrop.svelte";

  interface Props {
    eventId: number;
    onClose: () => void;
    onDone: (summary: WasitImportSummary) => void;
  }
  let { eventId, onClose, onDone }: Props = $props();

  let fileName = $state("");
  let preview = $state<WasitImportPreview | null>(null);
  let error = $state("");
  let isReading = $state(false);
  let isImporting = $state(false);

  const ACTION: Record<string, { label: string; tone: string }> = {
    baru: { label: "Baru", tone: "text-emerald-300" },
    ubah: { label: "Diperbarui", tone: "text-amber-300" },
    sama: { label: "Sudah ada", tone: "text-zinc-400" },
    duplikat: { label: "Ganda, dilewati", tone: "text-zinc-400" },
  };
  let rows = $derived(preview?.rows ?? []);
  let summary = $derived(Object.entries(ACTION).map(([key, a]) => ({ ...a, key, n: rows.filter((r) => r.action === key).length })).filter((s) => s.n > 0));
  let importable = $derived(rows.filter((r) => r.action === "baru" || r.action === "ubah"));

  async function read([file]: File[]) {
    error = "";
    preview = null;
    fileName = file.name;
    if (!/\.(xlsx|xls|ods|csv|txt)$/i.test(file.name)) {
      error = `${file.name} bukan file Excel atau CSV.`;
      return;
    }
    isReading = true;
    try {
      preview = await apiCall<WasitImportPreview>("preview_wasit_import", { eventId, fileName: file.name, base64Data: await fileToBase64(file) });
      if (preview.rows.length === 0) error = `Tidak ada nama wasit di ${file.name}.`;
    } catch (err) {
      error = reason(err);
    } finally {
      isReading = false;
    }
  }

  async function run() {
    isImporting = true;
    error = "";
    try {
      onDone(await apiCall<WasitImportSummary>("import_wasits", { eventId, rows: importable }));
    } catch (err) {
      error = reason(err);
    } finally {
      isImporting = false;
    }
  }
</script>

<Dialog
  title="Ambil wasit dari Excel"
  submit={importable.length > 0 ? `Masukkan ${importable.length} wasit` : "Masukkan"}
  submitting="Memasukkan…"
  busy={isImporting}
  disabled={importable.length === 0}
  {error}
  width="max-w-4xl"
  outside={false}
  onclose={onClose}
  onsubmit={run}
>
  <FileDrop
    title={rows.length > 0 ? fileName : "Pilih file Excel, bisa juga diseret ke sini"}
    hint="Judul kolom: Nama, Perguruan, Kab/Kota, Lisensi, No Lisensi, Keterangan"
    pick={rows.length > 0 ? "Ganti file" : "Pilih file"}
    accept=".xlsx,.xls,.ods,.csv"
    slim={rows.length > 0}
    disabled={isReading || isImporting}
    onfiles={read}
  />

  {#if isReading}
    <div out:bonesOut class="bones mt-4 space-y-2.5" role="status">
      <span class="sr-only">Membaca {fileName}</span>
      {#each { length: 5 } as _, i (i)}<div class="bone h-9"></div>{/each}
    </div>
  {:else if rows.length > 0}
    <div in:pop>
      <p class="mt-4 flex flex-wrap gap-x-5 gap-y-1 text-sm font-semibold tabular-nums" role="status">
        {#each summary as s (s.key)}<span class={s.tone}>{s.n} {s.label.toLowerCase()}</span>{/each}
      </p>
      {#if importable.length === 0}<p class="mt-2 text-sm text-zinc-300">Semua wasit di file ini sudah ada di daftar.</p>{/if}
      <div class="mt-3 rounded-xl border border-white/[0.08] overflow-hidden">
        <table class="w-full table-fixed text-left text-sm">
          <thead class="bg-[#111215] text-zinc-400 text-[13px]">
            <tr>
              <th scope="col" class="px-3 py-2 font-semibold w-[28%]">Nama</th>
              <th scope="col" class="px-3 py-2 font-semibold">Asal</th>
              <th scope="col" class="px-3 py-2 font-semibold">Lisensi</th>
              <th scope="col" class="px-3 py-2 font-semibold">Keterangan</th>
              <th scope="col" class="px-3 py-2 font-semibold w-36">Status</th>
            </tr>
          </thead>
          <tbody>
            {#each rows as r, i (i)}
              <tr class="border-t border-white/[0.06] align-top {r.action === 'sama' || r.action === 'duplikat' ? 'text-zinc-400' : 'text-zinc-100'}">
                <td class="px-3 py-2 font-semibold break-words">{r.nama}</td>
                <td class="px-3 py-2 break-words">{[r.kab_kota, r.perguruan].filter(Boolean).join(" · ")}</td>
                <td class="px-3 py-2 break-words">{[r.lisensi, r.no_lisensi].filter(Boolean).join(" · ")}</td>
                <td class="px-3 py-2 break-words">{r.keterangan ?? ""}</td>
                <td class="px-3 py-2 font-semibold {ACTION[r.action]?.tone}">{ACTION[r.action]?.label ?? r.action}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    </div>
  {/if}
</Dialog>
