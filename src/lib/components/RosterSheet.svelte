<script lang="ts">
  /**
   * Master roster: one A4 landscape page per day (four tatamis at most), every tatami a table of its
   * own so that nothing lines up that does not happen at the same time. The caller gives the paper
   * in `frame`; a page fills it.
   */
  import { tick, type Snippet } from "svelte";
  import { AMBRILINDO_LOGO_DATA_URL, FORKI_LOGO_DATA_URL } from "$lib/assets_base64";
  import { clockText, type DaySchedule, type UnscheduledClass } from "$lib/roster_scheduler";
  import { blockItems, blockName, classLabel, rosterDay, rosterTitle, rowTone, splitPage, wholePages, type RosterPage } from "$lib/roster_sheet";

  interface Props {
    days: DaySchedule[];
    notPlayed: UnscheduledClass[];
    /** Names of what still has to get a place. */
    waiting?: string[];
    merged?: Map<number, string[]>;
    timezone: string;
    eventName: string;
    kopNama?: string;
    kopAlamat?: string;
    kopKontak?: string;
    kopLogo?: string | null;
    /** Printed although the checks failed. */
    draft?: boolean;
    frame: Snippet<[Snippet, number]>;
    /** The sheets, for the check of the markup. */
    el?: HTMLElement | null;
  }

  let {
    days,
    notPlayed,
    waiting = [],
    merged,
    timezone,
    eventName,
    kopNama = "",
    kopAlamat = "",
    kopKontak = "",
    kopLogo = null,
    draft = false,
    frame,
    el = $bindable(null),
  }: Props = $props();

  let whole = $derived(wholePages(days));
  let split = $state.raw<RosterPage[] | null>(null);
  let pages = $derived(split ?? whole);

  const dayTitle = (d: DaySchedule) => rosterDay({ label: `Hari ${d.dayIndex}`, tanggal: d.dateIso });
  const unit = (n: number, u: string) => (u === "TIM" ? `${n} Tim` : String(n));
  const entriesText = (t: DaySchedule["tatamis"][number]) => [t.totalEntries || !t.totalTeams ? `${t.totalEntries} Psrt` : "", t.totalTeams ? `${t.totalTeams} Tim` : ""].filter(Boolean).join(" + ");
  const groups = $derived(
    (["OPEN", "FESTIVAL"] as const)
      .map((category) => ({ category, list: notPlayed.filter((c) => c.category === category) }))
      .filter((g) => g.list.length > 0)
  );

  /** Largest and smallest text of the rows, in px: 9.5pt and 7pt. */
  const LARGEST = 12.67;
  const SMALLEST = 9.34;

  const sheets = () => [...(el?.querySelectorAll<HTMLElement>(".roster-page") ?? [])];
  /** Two pixels to spare: print rounds lines differently. */
  const fits = () => sheets().every((p) => used(p) + 2 <= p.querySelector<HTMLElement>(".roster-body")!.clientHeight);
  /** Height of the content: scrollHeight is never less than the box itself. */
  const used = (sheet: HTMLElement) => {
    const parts = [...sheet.querySelector<HTMLElement>(".roster-body")!.children] as HTMLElement[];
    return parts.reduce((n, c) => n + c.offsetHeight, 0) + 5 * Math.max(0, parts.length - 1);
  };

  /** Smaller than this only when the page is full, not to keep a name on one line. */
  const COMFORTABLE = 10.67;
  const setSize = (size: number) => el!.style.setProperty("--fs", `${size}px`);
  const wrapped = () => [...el!.querySelectorAll<HTMLElement>(".name")].reduce((n, name) => n + name.getClientRects().length - 1, 0);

  /** The size with the fewest lines; of those the largest. */
  function bestText(): boolean {
    let best: { size: number; lines: number } | null = null;
    for (let size = LARGEST; size > SMALLEST; size -= 0.33) {
      if (best && size < COMFORTABLE) break;
      setSize(size);
      if (!fits()) continue;
      const lines = wrapped();
      if (!best || lines < best.lines) best = { size, lines };
    }
    setSize(best?.size ?? SMALLEST);
    return !!best || fits();
  }

  function divide(): RosterPage[] {
    return sheets().flatMap((sheet, i) => {
      const body = sheet.querySelector<HTMLElement>(".roster-body")!;
      if (used(sheet) + 2 <= body.clientHeight) return [whole[i]];
      const blocks = [...body.querySelectorAll<HTMLElement>(".roster-block")];
      const rows = blocks.map((b) => [...b.querySelectorAll<HTMLElement>(".roster-column")].map((c) => [...c.querySelectorAll<HTMLElement>("tbody > tr")].map((r) => r.offsetHeight + 0.5)));
      const frames = blocks.map((b, k) => b.offsetHeight - Math.max(0, ...rows[k].map((c) => c.reduce((n, h) => n + h, 0))));
      const banner = body.querySelector<HTMLElement>(".roster-break")?.offsetHeight ?? 0;
      return splitPage(whole[i], { room: body.clientHeight - 6, banner: banner + 8, blockFrame: Math.max(...frames) + 10, rows });
    });
  }

  let run = 0;
  $effect(() => {
    void [whole, notPlayed, waiting, draft, merged];
    if (!el) return;
    const mine = ++run;
    split = null;
    void (async () => {
      await tick();
      await document.fonts?.ready;
      if (mine !== run || !el) return;
      if (bestText()) return;
      split = divide();
      await tick();
      if (mine === run && el) bestText();
    })();
  });

  let logoFailed = $state(false);
  $effect(() => {
    void kopLogo;
    logoFailed = false;
  });
</script>

{#snippet badges(c: DaySchedule["tatamis"][number]["items"][number])}
  {#if c.category === "FESTIVAL"}<b class="pill fes">FES</b>{/if}{#if !c.isText}<b class="pill {c.discipline === 'KATA' ? 'kata' : 'kum'}">{c.discipline === "KATA" ? "KATA" : "KUM"}</b
    >{#if c.gender}<b class="pill {c.gender === 'PUTRA' ? 'pa' : 'pi'}">{c.gender === "PUTRA" ? "PA" : "PI"}</b>{/if}{/if}
{/snippet}

{#snippet sheet(page: RosterPage, isLastOfDay: boolean)}
  {@const title = dayTitle(page.day)}
  <div class="roster-page">
    <!-- not <header>: the print styles of the app hide those -->
    <div class="roster-head">
      {#if kopLogo && !logoFailed}
        <img src={kopLogo} class="logo" alt="" onerror={() => (logoFailed = true)} />
      {:else}
        <img src={FORKI_LOGO_DATA_URL} class="logo" alt="FORKI" />
        <img src={AMBRILINDO_LOGO_DATA_URL} class="logo wide" alt="Ambrilindo" />
      {/if}
      <div class="who">
        <h3>{eventName || kopNama}</h3>
        {#if eventName && kopNama && kopNama !== eventName}<p class="org">{kopNama}</p>{/if}
        {#if kopAlamat || kopKontak}<p>{[kopAlamat.replace(/\s*\n\s*/g, ", "), kopKontak].filter(Boolean).join(" • ")}</p>{/if}
      </div>
      {#if draft}<div class="draft">DRAF, BELUM LOLOS PEMERIKSAAN</div>{/if}
      <div class="day">
        <div class="day-title">{title.title.toUpperCase()}{page.part > 0 ? " (LANJUTAN)" : ""}{title.date ? ` • ${title.date}` : ""}</div>
        <div class="day-start">MULAI {clockText(page.day.startMin)} {timezone}</div>
      </div>
    </div>
    <div class="legend">
      <span>Legenda:</span>
      <span><b class="pill fes">FES</b> Festival</span>
      <span><b class="pill kata">KATA</b> Kata</span>
      <span><b class="pill kum">KUM</b> Kumite</span>
      <span><b class="pill pa">PA</b> Putra</span>
      <span><b class="pill pi">PI</b> Putri</span>
      <span>Psrt = Peserta/Tim</span>
      <span>Prt = Est. Partai</span>
    </div>

    <div class="roster-body">
      {#each page.blocks as slice, b (slice.block)}
        {@const before = page.day.breaks[slice.block - 1]}
        {#if before && slice.from.every((f) => f === 0)}
          <div class="roster-break">{before.label.toUpperCase()} • {clockText(before.startMin)} – {clockText(before.endMin)} {timezone}</div>
        {/if}
        {#if slice.to.some((to, k) => to > slice.from[k])}
          <div class="roster-block" style="grid-template-columns: repeat({page.columns.length}, minmax(0, 1fr));">
            {#each page.columns as column, k (column)}
              {@const tatami = page.day.tatamis[column]}
              {@const items = blockItems(page.day, column, slice.block)}
              {@const shown = items.slice(slice.from[k], slice.to[k])}
              <section class="roster-column">
                <div class="card" class:small={b > 0}>
                  <span class="card-name">TATAMI {tatami.tatamiNumber}{#if tatami.homeGender && b === 0}<em>Utama {tatami.homeGender === "PUTRA" ? "Putra" : "Putri"}</em>{/if}</span>
                  {#if b === 0}
                    <span class="card-total">{tatami.totalMatches} Partai • {entriesText(tatami)}{#if tatami.items.length}&nbsp;• Selesai ±{clockText(tatami.endMin)}{/if}</span>
                  {/if}
                </div>
                {#if shown.length > 0}
                  <table>
                    <colgroup><col style="width: 2.1em" /><col style="width: 3.05em" /><col /><col style="width: 2.5em" /><col style="width: 1.75em" /></colgroup>
                    <thead>
                      <tr><th class="no">No</th><th class="jam">Jam</th><th class="kelas">Kelas Pertandingan</th><th class="psrt">Psrt</th><th class="prt">Prt</th></tr>
                    </thead>
                    <tbody>
                      {#each shown as c (c.sequenceNo)}
                        <tr class={rowTone(c)}>
                          <td class="no">#{c.sequenceNo}</td>
                          <td class="jam">{c.startTime}</td>
                          <td class="kelas"><span class="pills">{@render badges(c)}</span> <span class="name">{rosterTitle(c, merged)}</span></td>
                          <td class="psrt">{c.entryCount > 0 ? unit(c.entryCount, c.entryUnit) : ""}</td>
                          <td class="prt">{c.matchCount > 0 ? c.matchCount : ""}</td>
                        </tr>
                      {/each}
                    </tbody>
                  </table>
                {/if}
                {#if slice.block < page.day.breaks.length && shown.length > 0 && slice.to[k] === items.length}
                  <div class="until">Selesai {blockName(items[0].startMin)} ±{items[items.length - 1].endTime}</div>
                {/if}
              </section>
            {/each}
          </div>
        {/if}
      {/each}
    </div>

    <div class="roster-foot">
      <div class="note important">
        <b>PENTING:</b> Atlet &amp; official wajib berada di area pemanasan (marshalling) <b>30 menit sebelum Estimasi Jam</b> bertanding. Estimasi jam dapat maju/mundur mengikuti durasi aktual
        pertandingan.
      </div>
      {#if isLastOfDay}
        {#if waiting.length > 0}
          <div class="note"><b>BELUM DIJADWALKAN:</b> {waiting.join(", ")}</div>
        {/if}
        {#if groups.length > 0}
          <div class="note">
            <b>TIDAK DITANDINGKAN / PERLU MERGE</b>
            {#each groups as g}
              <div><b>{g.category}:</b> {g.list.map((c) => `${classLabel(c.name)} (${c.entryCount})`).join(", ")}</div>
            {/each}
          </div>
        {/if}
      {/if}
    </div>
  </div>
{/snippet}

<div bind:this={el} class="roster-sheets">
  {#each pages as page, i (`${page.day.dayIndex}-${page.columns[0]}-${page.part}`)}
    {#snippet content()}{@render sheet(page, i === pages.length - 1)}{/snippet}
    {@render frame(content, i)}
  {/each}
</div>

<style>
  .roster-sheets {
    --fs: 12px;
    display: contents;
  }
  .roster-page {
    box-sizing: border-box;
    width: 100%;
    height: 100%;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    gap: 5px;
    /* room for the outer lines: paper cuts off half a pixel */
    padding: 0 1px;
    background: #fff;
    color: #0f172a;
    font-family: "Segoe UI", Roboto, "Helvetica Neue", Arial, sans-serif;
    font-size: var(--fs);
    line-height: 1.25;
    text-align: left;
    -webkit-print-color-adjust: exact;
    print-color-adjust: exact;
  }
  .roster-page * {
    box-sizing: border-box;
  }

  .roster-head {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-shrink: 0;
  }
  .logo {
    height: 42px;
    max-width: 60px;
    object-fit: contain;
  }
  .logo.wide {
    height: 22px;
    max-width: 100px;
  }
  .who {
    flex: 1;
    min-width: 0;
  }
  .who h3 {
    margin: 0;
    font-size: 16px;
    font-weight: 800;
    line-height: 1.15;
    text-transform: uppercase;
  }
  .who p {
    margin: 1px 0 0;
    font-size: 10px;
    font-weight: 600;
    color: #1e293b;
  }
  .who .org {
    font-weight: 700;
  }
  .draft {
    padding: 5px 9px;
    border: 2px solid #b91c1c;
    color: #b91c1c;
    font-size: 12px;
    font-weight: 800;
  }
  .day {
    flex-shrink: 0;
    border: 1.5px solid #0f172a;
    border-radius: 5px;
    overflow: hidden;
    text-align: center;
    font-weight: 800;
  }
  .day-title {
    padding: 3px 12px;
    background: #0f172a;
    color: #fff;
    font-size: 13px;
  }
  .day-start {
    padding: 2px 12px 3px;
    font-size: 14px;
  }

  .legend {
    display: flex;
    flex-wrap: wrap;
    gap: 2px 12px;
    align-items: center;
    padding: 2px 6px;
    border: 1px solid #94a3b8;
    border-radius: 3px;
    font-size: 9.34px;
    font-weight: 600;
    flex-shrink: 0;
  }

  .pill {
    display: inline-block;
    padding: 0 0.3em;
    border-radius: 2px;
    font-size: 0.8em;
    font-weight: 800;
    line-height: 1.35;
    color: #fff;
    vertical-align: 0.06em;
  }
  .pills {
    white-space: nowrap;
  }
  .pills .pill {
    margin-right: 0.15em;
    font-size: 0.72em;
  }
  td.psrt,
  td.prt {
    font-weight: 600;
  }
  .pill.fes {
    background: #15803d;
  }
  .pill.kata {
    background: #2563eb;
  }
  .pill.kum {
    background: #dc2626;
  }
  .pill.pa {
    background: #172554;
  }
  .pill.pi {
    background: #86198f;
  }

  .roster-body {
    flex: 1;
    min-height: 0;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .roster-block {
    display: grid;
    gap: 8px;
    align-items: start;
    flex-shrink: 0;
  }
  .roster-column {
    border: 1px solid #64748b;
    border-radius: 3px;
    overflow: hidden;
  }
  .card {
    padding: 0.2em 0.45em 0.25em;
    background: #0f172a;
    color: #fff;
    font-weight: 700;
  }
  .card-name {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    font-size: 1.15em;
    font-weight: 800;
  }
  .card.small .card-name {
    font-size: 1em;
  }
  .card-name em {
    font-size: 0.8em;
    font-style: normal;
    font-weight: 700;
  }
  .card-total {
    display: block;
    font-size: 0.95em;
    white-space: nowrap;
  }

  table {
    width: 100%;
    border-collapse: collapse;
    table-layout: fixed;
  }
  tr {
    break-inside: avoid;
    page-break-inside: avoid;
  }
  th {
    padding: 0.1em 0.25em;
    background: #e2e8f0;
    font-size: 0.88em;
    font-weight: 800;
    text-align: left;
  }
  td {
    padding: 0.1em 0.2em 0.14em;
    line-height: 1.14;
    border-top: 1px solid #cbd5e1;
    vertical-align: middle;
    text-wrap: balance;
  }
  td.no,
  td.jam {
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }
  th.no,
  td.no {
    padding-right: 0;
  }
  td.jam {
    font-weight: 800;
  }
  th.psrt,
  td.psrt {
    padding-left: 0;
    text-align: right;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }
  th.prt,
  td.prt {
    padding-left: 0;
    padding-right: 0.3em;
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  tr.fes {
    background: #f0fdf4;
  }
  tr.kata {
    background: #eff6ff;
  }
  tr.kum {
    background: #fef2f2;
  }
  tr.fes td.no {
    border-left: 3px solid #16a34a;
  }
  tr.kata td.no {
    border-left: 3px solid #2563eb;
  }
  tr.kum td.no {
    border-left: 3px solid #dc2626;
  }
  .until {
    padding: 0.12em 0.45em;
    border-top: 1px solid #64748b;
    background: #f1f5f9;
    font-size: 0.92em;
    font-weight: 700;
    text-align: right;
  }

  .roster-break {
    flex-shrink: 0;
    padding: 2px 8px;
    border: 1px solid #b45309;
    border-radius: 3px;
    background: #fde68a;
    font-size: 12px;
    font-weight: 800;
    text-align: center;
  }

  .roster-foot {
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
    font-size: 9.34px;
    font-weight: 600;
  }
  .note {
    padding: 2px 6px;
    border: 1px solid #64748b;
    border-radius: 3px;
  }
  .note.important {
    border-color: #c2410c;
    background: #fff7ed;
  }
  .note.important b:first-child {
    color: #b91c1c;
  }
</style>
