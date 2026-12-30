<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import { printWithOrientation } from "$lib/print_helper";
  import { FORKI_LOGO_DATA_URL, AMBRILINDO_LOGO_DATA_URL } from "$lib/assets_base64";
  import { modal } from "$lib/modal";
  import type { FestivalRosterData, FestivalTatamiSection } from "$lib/types";
  import { PRIMARY, SECONDARY } from "./ListPage.svelte";
  import Segmented from "./Segmented.svelte";

  /** The festival roster on paper: one tatami per sheet, before it is printed. */
  interface Props {
    data: FestivalRosterData;
    /** Which tatami; can be changed here. */
    tatamiId?: number | "all";
    onclose: () => void;
  }
  let { data, tatamiId = $bindable("all"), onclose }: Props = $props();

  let printSections = $derived(data.sections.filter((s) => (tatamiId === "all" || s.tatami_id === tatamiId) && s.categories.length > 0));

  // --- Print rows: one tatami = category title rows + athlete rows numbered continuously ---
  type PrintRow =
    | { kind: "category"; key: string; name: string }
    | { kind: "athlete"; key: string; no: number; nama: string; perguruan: string; utusan: string; sabuk: "M" | "B" };

  function buildPrintRows(sec: FestivalTatamiSection): PrintRow[] {
    const rows: PrintRow[] = [];
    let no = 0;
    for (const cat of sec.categories) {
      rows.push({ kind: "category", key: `c${cat.id}`, name: cat.display_name });
      for (const m of cat.matches) {
        for (const [ath, sabuk] of [[m.aka, "M"], [m.ao, "B"]] as const) {
          if (!ath) continue;
          no += 1;
          rows.push({
            kind: "athlete",
            key: `a${cat.id}-${ath.id}-${sabuk}`,
            no,
            nama: ath.nama,
            perguruan: ath.perguruan,
            utusan: ath.utusan,
            sabuk,
          });
        }
      }
    }
    return rows;
  }

  let printOrgName = $derived(data.kop_surat?.nama_organisasi?.trim() || data.event_name || "");
  let printKopMeta = $derived.by(() => {
    const kop = data.kop_surat;
    if (!kop) return "";
    const alamat = (kop.alamat || "").split("\n").map((l) => l.trim()).filter(Boolean).join(", ");
    return [alamat, (kop.kontak || "").trim()].filter(Boolean).join("  •  ");
  });
  let printEventLine = $derived(
    data.kop_surat?.nama_organisasi?.trim() && data.event_name ? data.event_name : ""
  );
</script>

<div use:modal={{ onescape: onclose }} role="dialog" aria-modal="true" aria-label={t("Cetak roster festival")} class="fixed inset-0 z-50 bg-[#111215] flex flex-col overflow-y-auto px-6 pb-6 select-text text-black table-roster-modal-wrapper">
  <div class="no-print sticky top-0 z-10 bg-[#111215] py-4 mb-2 flex flex-wrap items-center gap-3 text-zinc-200 w-full max-w-[210mm] mx-auto select-none">
    <h3 class="text-lg font-black text-white tracking-tight">{t("Cetak roster")}</h3>
    <Segmented
      label={t("Tatami yang dicetak")}
      value={tatamiId}
      onpick={(v) => (tatamiId = v)}
      options={[{ value: "all", label: t("Semua") }, ...data.sections.map((s) => ({ value: s.tatami_id, label: t("Tatami {number}", { number: s.tatami_number }), off: s.categories.length === 0 ? t("Belum ada nomor tanding") : undefined }))]}
    />
    <div class="ml-auto flex items-center gap-2">
      <button type="button" onclick={onclose} class={SECONDARY}>{t("Tutup")}</button>
      <button type="button" data-first onclick={() => printWithOrientation("portrait", "8mm")} disabled={printSections.length === 0} class={PRIMARY}>{t("Cetak")}</button>
    </div>
  </div>

  <div class="roster-paper-stack">
    {#each printSections as sec (sec.tatami_id)}
      {@const rows = buildPrintRows(sec)}
      <div class="roster-sheet">
        <!-- div, not <header>: app.css hides every <header> in print -->
        <div class="roster-kop">
          <div class="roster-kop-logos">
            <img src={FORKI_LOGO_DATA_URL} alt="FORKI" class="roster-logo-forki" />
            <span class="roster-logo-divider"></span>
            <img src={AMBRILINDO_LOGO_DATA_URL} alt="Ambrilindo" class="roster-logo-ambrilindo" />
          </div>
          <div class="roster-kop-text">
            <div class="roster-kop-org">{printOrgName}</div>
            {#if printKopMeta}
              <div class="roster-kop-meta">{printKopMeta}</div>
            {/if}
            <div class="roster-kop-doc">
              {t("ROSTER FESTIVAL")}{#if printEventLine}<span class="roster-kop-event">  •  {printEventLine}</span>{/if}
            </div>
          </div>
        </div>

        <div class="roster-tatami-banner">
          <span class="roster-tatami-title">{t("TATAMI {number}", { number: sec.tatami_number })}</span>
          <span class="roster-tatami-meta">{t("{n} KATEGORI • {athletes} ATLET", { n: sec.categories.length, athletes: sec.total_athletes })}</span>
        </div>

        <table class="roster-table">
          <colgroup>
            <col class="col-no" />
            <col class="col-nama" />
            <col class="col-perguruan" />
            <col class="col-utusan" />
            <col class="col-sabuk" />
            <col class="col-check" />
          </colgroup>
          <thead>
            <tr>
              <th>{t("No")}</th>
              <th class="text-left">{t("Nama")}</th>
              <th class="text-left">{t("Perguruan", { ctx: "satu" })}</th>
              <th class="text-left">{t("Kontingen", { ctx: "satu" })}</th>
              <th>{t("Sabuk")}</th>
              <th>{t("Cek")}</th>
            </tr>
          </thead>
          <tbody>
            {#each rows as r (r.key)}
              {#if r.kind === "category"}
                <tr class="roster-cat-row">
                  <td colspan="6">{r.name}</td>
                </tr>
              {:else}
                <tr class={r.sabuk === "M" ? "roster-row-m" : "roster-row-b"}>
                  <td class="cell-center cell-bold">{r.no}</td>
                  <td class="cell-truncate cell-bold" title={r.nama}>{r.nama}</td>
                  <td class="cell-truncate" title={r.perguruan}>{r.perguruan}</td>
                  <td class="cell-truncate" title={r.utusan}>{r.utusan}</td>
                  <td class="cell-center cell-bold">
                    <span class="sabuk-pill {r.sabuk === 'M' ? 'sabuk-m' : 'sabuk-b'}">{r.sabuk}</span>
                  </td>
                  <td class="cell-center"><span class="check-box"></span></td>
                </tr>
              {/if}
            {/each}
          </tbody>
        </table>
      </div>
    {/each}
  </div>
</div>

<style>
  /* ===================== ROSTER FESTIVAL PRINT (A4 portrait) ===================== */
  .roster-paper-stack {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 16px;
  }
  .roster-sheet {
    width: 210mm;
    min-height: 297mm;
    padding: 8mm 10mm;
    box-sizing: border-box;
    background: #ffffff;
    color: #000000;
    font-family: Arial, Helvetica, sans-serif;
    box-shadow: 0 10px 25px -5px rgba(0, 0, 0, 0.4);
    -webkit-print-color-adjust: exact;
    print-color-adjust: exact;
  }

  .roster-kop {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    min-height: 52px;
    padding-bottom: 6px;
    border-bottom: 2px solid #0f172a;
  }
  .roster-kop-logos {
    position: absolute;
    left: 0;
    top: 50%;
    transform: translateY(-50%);
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .roster-logo-forki {
    height: 40px;
    width: auto;
    max-width: 44px;
    object-fit: contain;
  }
  .roster-logo-divider {
    width: 1.2px;
    height: 28px;
    background: #cbd5e1;
  }
  .roster-logo-ambrilindo {
    height: 22px;
    width: auto;
    max-width: 110px;
    object-fit: contain;
  }
  .roster-kop-text {
    width: 100%;
    padding: 0 170px;
    box-sizing: border-box;
    text-align: center;
  }
  .roster-kop-org {
    font-size: 14px;
    font-weight: 900;
    line-height: 1.15;
    text-transform: uppercase;
    color: #020617;
  }
  .roster-kop-meta {
    margin-top: 2px;
    font-size: 8.5px;
    color: #334155;
    line-height: 1.25;
  }
  .roster-kop-doc {
    margin-top: 4px;
    font-size: 10px;
    font-weight: 800;
    letter-spacing: 0.12em;
    color: #1e293b;
    white-space: pre;
  }
  .roster-kop-event {
    font-weight: 700;
    letter-spacing: 0.02em;
  }

  .roster-tatami-banner {
    display: flex;
    align-items: center;
    justify-content: center;
    position: relative;
    margin-top: 6px;
    padding: 4px 8px;
    background: #e4dac4;
    border: 1.5px solid #000000;
    border-radius: 3px 3px 0 0;
  }
  .roster-tatami-title {
    font-size: 13.5px;
    font-weight: 900;
    letter-spacing: 0.1em;
  }
  .roster-tatami-meta {
    position: absolute;
    right: 8px;
    font-size: 8.5px;
    font-weight: 700;
    color: #3f3a2e;
    white-space: pre;
  }

  .roster-table {
    width: 100%;
    table-layout: fixed;
    border-collapse: collapse;
    border: 1.5px solid #000000;
    border-top: none;
    font-size: 9.5px;
  }
  .roster-table .col-no { width: 32px; }
  .roster-table .col-nama { width: 35%; }
  .roster-table .col-perguruan { width: 20%; }
  .roster-table .col-utusan { width: 30%; }
  .roster-table .col-sabuk { width: 46px; }
  .roster-table .col-check { width: 70px; }
  .roster-table thead {
    display: table-header-group;
  }
  .roster-table th {
    background: #e4dac4;
    border: 1px solid #000000;
    padding: 3px 4px;
    font-size: 9px;
    font-weight: 800;
    text-transform: uppercase;
    text-align: center;
  }
  .roster-table th.text-left {
    text-align: left;
  }
  .roster-table td {
    border: 1px solid #000000;
    padding: 2.2px 4px;
    height: 18px;
    line-height: 1.15;
    vertical-align: middle;
  }
  .roster-table tr {
    break-inside: avoid;
    page-break-inside: avoid;
  }
  .roster-cat-row td {
    background: #efe8d8;
    font-size: 10.5px;
    font-weight: 800;
    text-align: center;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .roster-cat-row {
    break-after: avoid;
    page-break-after: avoid;
  }
  .cell-center { text-align: center; }
  .cell-bold { font-weight: 700; }
  .cell-truncate {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .sabuk-pill {
    display: inline-block;
    min-width: 16px;
    padding: 0 3px;
    border-radius: 2px;
    font-size: 9px;
    font-weight: 900;
    line-height: 13px;
  }
  .sabuk-m { background: #fde2e2; color: #991b1b; }
  .sabuk-b { background: #dbeafe; color: #1e3a8a; }
  .check-box {
    display: inline-block;
    width: 10px;
    height: 10px;
    border: 1px solid #000000;
    border-radius: 1.5px;
    background: #ffffff;
    vertical-align: middle;
  }

  @media print {
    :global(body) {
      background: #ffffff !important;
      -webkit-print-color-adjust: exact !important;
      print-color-adjust: exact !important;
    }
    .no-print {
      display: none !important;
    }
    /* Un-fix the preview wrapper so the sheets paginate naturally */
    .table-roster-modal-wrapper {
      position: static !important;
      inset: auto !important;
      z-index: auto !important;
      background: transparent !important;
      padding: 0 !important;
      margin: 0 !important;
      width: 100% !important;
      height: auto !important;
      max-height: none !important;
      overflow: visible !important;
      display: block !important;
    }
    .roster-paper-stack {
      display: block;
      gap: 0;
    }
    .roster-sheet {
      width: 100%;
      min-height: 0;
      padding: 0;
      box-shadow: none;
      break-after: page;
      page-break-after: always;
    }
    .roster-sheet:last-child {
      break-after: auto;
      page-break-after: auto;
    }
  }
</style>
