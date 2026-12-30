<script lang="ts">
  import { locale, t } from "$lib/i18n.svelte";
  /**
   * The roster on ONE A4 landscape sheet, always: the days below each other, a column per tatami, and
   * per class its turn, its name and how many take part. The festival is one row per tatami, and no
   * name takes a second line. Times are on the roster per tatami. The text gets as large as the sheet
   * allows. The caller gives the paper in `frame`.
   */
  import { tick, untrack, type Snippet } from "svelte";
  import { AMBRILINDO_LOGO_DATA_URL, FORKI_LOGO_DATA_URL } from "$lib/assets_base64";
  import { clockText, type DaySchedule, type UnscheduledClass } from "$lib/roster_scheduler";
  import { piece } from "$lib/print_design/fields";
  import type { BlockStyle } from "$lib/print_design/types";
  import { breakName } from "$lib/timetable_helpers";
  import { classLabel, dayParts, daysTitle, hasOpenClasses, rosterDay } from "$lib/roster_sheet";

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
    /** Also gets how many sheets there are (one), and the days on it. */
    frame: Snippet<[Snippet, number, number, { title: string; start: string }]>;
    /** The sheet has a design of its own: only the roster, without the head. */
    box?: { w: number; h: number; scale: number } | null;
    look?: BlockStyle | null;
    /** How many sheets it takes. */
    oncount?: (n: number) => void;
    /** So much on it that the text is hard to read. */
    oncrowded?: (crowded: boolean) => void;
    /** The sheet, for the check of the markup. */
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
    box = null,
    look = null,
    oncount,
    oncrowded,
    el = $bindable(null),
  }: Props = $props();

  let used = $derived(days.filter((d) => d.tatamis.some((t) => t.items.length > 0)));
  let shown = $derived(used.length > 0 ? used : days);
  /** Nobody entered: that is not worth a place on paper. */
  let alone = $derived(notPlayed.filter((c) => c.entryCount > 0).map((c) => `${c.category === "FESTIVAL" ? `${t("Festival")} ` : ""}${classLabel(c.name).replace(/ (?=[-+]\d)/g, "\u00a0")}`));
  const printedAt = new Date().toLocaleString(locale(), { day: "numeric", month: "short", year: "numeric", hour: "2-digit", minute: "2-digit" }).replace(/,/g, "").replace(/(\d{2})\.(\d{2})$/, "$1:$2");

  const barTitle = (d: DaySchedule) => {
    const { title, date } = rosterDay({ label: t("Hari {n}", { n: d.dayIndex }), tanggal: d.dateIso });
    return [title, date].filter(Boolean).join(" • ");
  };
  const totals = (it: DaySchedule["tatamis"][number]) =>
    [t("{n} partai", { n: it.totalMatches }), it.totalEntries || !it.totalTeams ? t("{n} atlet", { n: it.totalEntries }) : "", it.totalTeams ? t("{n} tim", { n: it.totalTeams }) : ""].filter(Boolean).join(" • ");

  let oneFestival = $derived(hasOpenClasses(shown));
  /** Tatamis below each other instead of beside each other, when there are too many for the width. */
  let bands = $state(1);
  const bandsOf = (d: DaySchedule) => {
    const size = Math.max(1, Math.ceil(d.tatamis.length / bands));
    return Array.from({ length: Math.ceil(d.tatamis.length / size) }, (_, i) => ({ ...d, tatamis: d.tatamis.slice(i * size, (i + 1) * size) }));
  };

  /** Text of the rows in px: 11pt at most, 4.5pt at least. Below 7pt another arrangement is tried. */
  const LARGEST = 14.67;
  const COMFORTABLE = 9.34;
  const SMALLEST = 6;
  const READABLE = 7.34;
  const TIGHT = 0.2;
  /** A long name may be this much smaller than the others to stay on its line. */
  const SQUEEZE = 0.88;

  const part = (name: string) => el!.querySelector<HTMLElement>(name)!;
  const set = (name: string, value: string | number) => el!.style.setProperty(name, String(value));
  /** Two pixels to spare: print rounds lines differently. */
  const fits = (scale = 1) => part(".roster-flow").offsetHeight * scale + 2 <= part(".roster-body").clientHeight;
  const lines = () => [...el!.querySelectorAll<HTMLElement>(".line")];
  /** Room for a line by what it needs: under 1 it sticks out. */
  const room = (line: HTMLElement) => line.parentElement!.getBoundingClientRect().width / Math.max(1, line.getBoundingClientRect().width);

  function largest(): number {
    const strict = lines().filter((l) => !("free" in l.dataset));
    for (let size = LARGEST; size >= SMALLEST; size -= 0.33) {
      set("--fs", `${size}px`);
      if (fits() && strict.every((l) => room(l) >= SQUEEZE)) return size;
    }
    return 0;
  }

  async function fit(current: () => boolean) {
    let best = { bands: 1, side: 1, size: 0 };
    const most = Math.max(1, ...shown.map((d) => d.tatamis.length));
    for (let n = 1; n <= most && best.size < COMFORTABLE; n++) {
      bands = n;
      await tick();
      if (!current()) return;
      set("--k", 1);
      set("--pad", `${TIGHT}em`);
      lines().forEach((l) => (l.style.fontSize = ""));
      for (let side = 1; side <= shown.length && best.size < COMFORTABLE; side++) {
        set("--side", side);
        const size = largest();
        if (size > best.size * 1.1) best = { bands: n, side, size };
      }
    }
    bands = best.bands;
    await tick();
    if (!current()) return;
    set("--side", best.side);
    set("--fs", `${best.size || SMALLEST}px`);
    lines().forEach((l) => (l.style.fontSize = ""));
    const tight = lines().map((l) => [l, room(l)] as const).filter(([, r]) => r < 1);
    tight.forEach(([l, r]) => (l.style.fontSize = `${Math.floor(r * 98) / 100}em`));
    // Room that is left makes the rows higher.
    for (let pad = TIGHT; best.size && pad <= 0.5; pad += 0.03) {
      set("--pad", `${pad}em`);
      if (fits()) continue;
      set("--pad", `${pad - 0.03}em`);
      break;
    }
    // Nothing may fall off the sheet, however much there is.
    let k = 1;
    while (!best.size && !fits(k) && k > 0.1) set("--k", (k -= 0.02));
    oncrowded?.((best.size || SMALLEST) * k < READABLE);
  }

  /** Height of the kop surat the rows were fitted under. */
  let headHeight = 0;
  const headNow = () => el?.querySelector<HTMLElement>(".roster-head")?.offsetHeight ?? 0;

  $effect(() => oncount?.(1));

  let run = 0;
  function fitAll() {
    const mine = ++run;
    void (async () => {
      await tick();
      await document.fonts?.ready;
      if (mine !== run || !el) return;
      headHeight = headNow();
      await fit(() => mine === run && !!el);
    })();
  }
  $effect(() => {
    void [shown, alone, waiting, draft, merged, box?.w, box?.h, box?.scale, look];
    if (el) untrack(fitAll);
  });
  // The kop surat takes another line, or one less: the rows have to fit under it again.
  $effect(() => {
    void [eventName, kopNama, kopAlamat, kopKontak, kopLogo];
    if (!el) return;
    const timer = setTimeout(() => headHeight > 0 && headNow() !== headHeight && fitAll(), 150);
    return () => clearTimeout(timer);
  });

  let logoFailed = $state(false);
  $effect(() => {
    void kopLogo;
    logoFailed = false;
  });
</script>

{#snippet sheet()}
  <div class="roster-page" class:bare={!!box} class:recoloured={!!look?.head}>
    {#if !box}
      <!-- not <header>: the print styles of the app hide those -->
      <div class="roster-head">
        {#if kopLogo && !logoFailed}
          <img src={kopLogo} class="logo" alt="" {...piece("logo", t("Logo event"))} data-src="field:logo_roster" onerror={() => (logoFailed = true)} />
        {:else}
          <img src={FORKI_LOGO_DATA_URL} class="logo" alt="FORKI" {...piece("logo", t("Logo event"))} data-src="field:logo_roster" />
        {/if}
        <img src={AMBRILINDO_LOGO_DATA_URL} class="logo wide" alt="Ambrilindo" {...piece("ambrilindo", t("Logo Ambrilindo"))} data-src="img:ambrilindo" />
        <div class="who">
          <h3 {...piece("event", t("Nama event"), "{nama_event}")}>{eventName || kopNama}</h3>
          {#if eventName && kopNama && kopNama !== eventName}<p {...piece("penyelenggara", t("Penyelenggara"), "{penyelenggara}")}>{kopNama}</p>{/if}
          {#if kopAlamat || kopKontak}<p {...piece("alamat", t("Alamat dan kontak"), "{alamat_kontak}")}>{[kopAlamat.replace(/\s*\n\s*/g, ", "), kopKontak].filter(Boolean).join(" • ")}</p>{/if}
          <p class="doc" {...piece("judul", t("Judul"))}>{t("ROSTER PERTANDINGAN")}</p>
        </div>
        {#if draft}<div class="draft">{t("DRAF, BELUM LOLOS PEMERIKSAAN")}</div>{/if}
      </div>
    {/if}
    <div class="roster-body" {...box ? {} : piece("isi", t("Roster"))} data-block>
      <div class="roster-flow">
        <div class="roster-days">
          {#each shown as day (day.dayIndex)}
            <section class="roster-day">
              <div class="day-bar"><b>{barTitle(day)}</b><span>{t("Mulai {time} {timezone}", { time: clockText(day.startMin), timezone })}</span></div>
              {#each bandsOf(day) as band, n (n)}
                <table>
                  <thead>
                    <tr>
                      {#each band.tatamis as it (it.tatamiIndex)}
                        <th><div><span class="line" data-free>{t("TATAMI {number}", { number: it.tatamiNumber })}{#if it.items.length > 0}{" "}<span class="sum">({totals(it)})</span>{/if}</span></div></th>
                      {/each}
                    </tr>
                  </thead>
                  <tbody>
                    {#each dayParts(band, oneFestival, merged) as { pause, rows }, b (b)}
                      {#if pause}
                        <tr class="pause"><td colspan={band.tatamis.length}>{breakName(pause.label)} • {clockText(pause.startMin)} – {clockText(pause.endMin)}</td></tr>
                      {/if}
                      {#each rows as row, r (r)}
                        <tr>
                          {#each row as c, k (k)}
                            {#if c}
                              <td class:fes={c.festival}>
                                <div class="class"><span class="no">#{c.no}</span><span class="title"><span class="line" data-free={c.free ? "" : undefined}>{c.name}</span></span>{#if c.count > 0}<span class="count">({c.count})</span>{/if}</div>
                              </td>
                            {:else}
                              <td class="none">-</td>
                            {/if}
                          {/each}
                        </tr>
                      {/each}
                    {/each}
                  </tbody>
                </table>
              {/each}
            </section>
          {/each}
        </div>

        <div class="roster-foot">
          <div class="notes">
            {#if !look?.hide?.includes("catatan")}
              <div class="important">
                <b>{t("PENTING")}</b><span>{look?.words?.catatan || t("Jam di jadwal ini perkiraan. Atlet dan official wajib berada di area pemanasan 30 menit sebelum partai dimulai.")}</span>
              </div>
            {/if}
            {#if waiting.length > 0}<div class="note"><b>{t("Belum dijadwalkan:")}</b> {waiting.join(", ")}</div>{/if}
            {#if alone.length > 0}<div class="note"><b>{t("Tidak dimainkan:")}</b> {alone.join(", ")}</div>{/if}
          </div>
          <span class="printed">{t("Dicetak: {date} • Ambrilindo", { date: printedAt })}</span>
        </div>
      </div>
    </div>
  </div>
{/snippet}

<div bind:this={el} class="roster-sheets">
  {@render frame(sheet, 0, 1, { title: daysTitle(shown), start: shown.length > 0 ? t("MULAI {time} {timezone}", { time: clockText(shown[0].startMin), timezone }) : "" })}
</div>

<style>
  .roster-sheets {
    --fs: 12px;
    --side: 1;
    --k: 1;
    --pad: 0.2em;
    display: contents;
  }
  .roster-page {
    box-sizing: border-box;
    width: 100%;
    height: 100%;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    gap: 6px;
    /* room for the outer lines: paper cuts off half a pixel */
    padding: 0 1px;
    background: #fff;
    color: #0f172a;
    font-family: "Segoe UI", Roboto, "Helvetica Neue", Arial, sans-serif;
    font-size: var(--fs);
    line-height: 1.2;
    text-align: left;
    -webkit-print-color-adjust: exact;
    print-color-adjust: exact;
  }
  /* The sheet gives the head and the colour. */
  .roster-page.bare {
    background: transparent;
    padding: 0;
  }
  .roster-page * {
    box-sizing: border-box;
  }

  .roster-head {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-shrink: 0;
    padding-bottom: 6px;
    border-bottom: 1.5px solid #cbd5e1;
  }
  .logo {
    height: 38px;
    max-width: 60px;
    object-fit: contain;
  }
  .logo.wide {
    height: 32px;
    max-width: 92px;
    padding-left: 10px;
    border-left: 1.5px solid #cbd5e1;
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
    font-weight: 700;
    color: #1e293b;
  }
  .who .doc {
    font-size: 12px;
    font-weight: 800;
    letter-spacing: 0.03em;
    color: #1e293b;
  }
  .draft {
    padding: 5px 9px;
    border: 2px solid #b91c1c;
    color: #b91c1c;
    font-size: 12px;
    font-weight: 800;
  }

  .roster-body {
    flex: 1;
    min-height: 0;
    overflow: hidden;
  }
  .roster-flow {
    width: calc(100% / var(--k));
    transform: scale(var(--k));
    transform-origin: 0 0;
  }
  .roster-days {
    display: grid;
    grid-template-columns: repeat(var(--side), minmax(0, 1fr));
    gap: 0.5em 0.9em;
    align-items: start;
  }
  .day-bar {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 1em;
    margin-bottom: 0.2em;
    padding: 0.18em 0.5em;
    border: 1px solid #cbd5e1;
    border-left: 3px solid var(--blk-head, #b91c1c);
    background: #f8fafc;
  }
  .day-bar b {
    font-weight: 800;
    text-transform: uppercase;
    color: #b91c1c;
  }
  .recoloured .day-bar b {
    color: #0f172a;
  }
  .day-bar span {
    font-size: 0.88em;
    font-weight: 700;
    white-space: nowrap;
    color: #1e293b;
  }

  table {
    width: 100%;
    border-collapse: collapse;
    table-layout: fixed;
    border: 1px solid #94a3b8;
    background: #fff;
  }
  table + table {
    margin-top: 0.3em;
  }
  th {
    padding: 0.2em 0.35em;
    border: 1px solid #94a3b8;
    border-bottom: 1.5px solid #64748b;
    background: var(--blk-head, #f1f5f9);
    color: var(--blk-head-text, #0f172a);
    font-weight: 800;
    text-align: center;
  }
  .sum {
    font-size: 0.8em;
    font-weight: 700;
    text-transform: uppercase;
  }
  td {
    padding: var(--pad) 0.5em;
    border: 1px solid #cbd5e1;
    vertical-align: middle;
  }
  tbody tr:nth-child(even) td {
    background: #fafafa;
  }
  .class {
    display: flex;
    align-items: center;
    gap: 0.45em;
  }
  .no {
    flex-shrink: 0;
    min-width: 1.9em;
    padding: 0.05em 0.25em;
    border-radius: 2px;
    background: #e2e8f0;
    font-size: 0.8em;
    font-weight: 800;
    text-align: center;
  }
  .title {
    flex: 1;
    min-width: 0;
    font-weight: 800;
    line-height: 1.12;
  }
  .line {
    display: inline-block;
    white-space: nowrap;
  }
  .count {
    flex-shrink: 0;
    font-weight: 800;
    color: #0369a1;
  }
  tbody tr td.fes {
    background: #fef9c3;
  }
  td.fes .no {
    background: #fde68a;
  }
  td.none {
    text-align: center;
    color: #94a3b8;
  }
  tbody tr.pause td {
    padding-block: 0.12em;
    border-block: 1.5px dashed #0284c7;
    background: #f0fdf4;
    color: #0369a1;
    font-size: 0.92em;
    font-weight: 800;
    text-align: center;
    text-transform: uppercase;
  }

  .roster-foot {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    margin-top: 6px;
    padding-top: 4px;
    border-top: 1.5px solid #94a3b8;
    font-size: 9.34px;
    font-weight: 700;
  }
  .notes {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .important {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 2px 6px;
    border: 1px solid #fde68a;
    border-left: 3px solid #d97706;
    background: #fffbeb;
    color: #7c2d12;
    font-weight: 700;
  }
  .important b {
    flex-shrink: 0;
    padding: 1px 5px;
    border-radius: 2px;
    background: #b45309;
    color: #fff;
    font-weight: 800;
  }
  .printed {
    flex-shrink: 0;
    padding-top: 4px;
    font-size: 8.5px;
    color: #334155;
  }
</style>
