<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  /**
   * Roster for the table of one tatami: A4 portrait, one page per tatami per day, large enough to
   * read from two metres, with room to tick off and to write the real times.
   */
  import { tick, type Snippet } from "svelte";
  import { AMBRILINDO_LOGO_DATA_URL, FORKI_LOGO_DATA_URL } from "$lib/assets_base64";
  import { clockText, phaseRank, type DaySchedule, type ScheduledClass } from "$lib/roster_scheduler";
  import { breakName } from "$lib/timetable_helpers";
  import { phaseLabels, rosterDay, rosterTitle, rowTone } from "$lib/roster_sheet";

  interface Props {
    days: DaySchedule[];
    merged?: Map<number, string[]>;
    timezone: string;
    eventName: string;
    kopNama?: string;
    kopLogo?: string | null;
    /** Printed although the checks failed. */
    draft?: boolean;
    frame: Snippet<[Snippet, number]>;
    el?: HTMLElement | null;
  }
  let { days, merged, timezone, eventName, kopNama = "", kopLogo = null, draft = false, frame, el = $bindable(null) }: Props = $props();

  let pages = $derived(days.flatMap((day) => day.tatamis.filter((t) => t.items.length > 0).map((tatami) => ({ day, tatami }))));

  type Line = { bar: string; rest: boolean } | { item: ScheduledClass };

  /** Bars between the rows: a new phase, or a break. */
  function lines(day: DaySchedule, items: ScheduledClass[]): Line[] {
    const out: Line[] = [];
    let block = 0;
    let phase = 0;
    for (const item of items) {
      for (; block < item.blockIndex; block++) {
        const b = day.breaks[block];
        out.push({ bar: `${breakName(b.label).toUpperCase()} ${clockText(b.startMin)} – ${clockText(b.endMin)}`, rest: true });
        phase = 0;
      }
      const now = item.isText ? 0 : phaseRank(item);
      if (now !== phase && now > 0) out.push({ bar: phaseLabels()[now], rest: false });
      phase = now;
      out.push({ item });
    }
    return out;
  }

  /** 12pt down to 10pt; only a very long day goes a little below that, and then on to a next page. */
  const SIZES = [16, 15.3, 14.7, 14, 13.33, 12.5, 11.7, 10.67];

  let run = 0;
  $effect(() => {
    void [pages, merged, draft];
    if (!el) return;
    const mine = ++run;
    void (async () => {
      await tick();
      if (mine !== run || !el) return;
      for (const sheet of el.querySelectorAll<HTMLElement>(".tatami-page")) {
        const paper = sheet.parentElement!;
        const room = paper.clientHeight - parseFloat(getComputedStyle(paper).paddingTop) - parseFloat(getComputedStyle(paper).paddingBottom);
        for (const size of SIZES) {
          sheet.style.setProperty("--fs", `${size}px`);
          if (sheet.offsetHeight + 4 <= room) break;
        }
      }
    })();
  });
</script>

<div bind:this={el} style="display: contents;">
  {#each pages as { day, tatami }, i (`${day.dayIndex}-${tatami.tatamiIndex}`)}
    {@const title = rosterDay({ label: t("Hari {n}", { n: day.dayIndex }), tanggal: day.dateIso })}
    {#snippet content()}
      <div class="tatami-page">
        <!-- not <header>: the print styles of the app hide those -->
        <div class="head">
          <img src={kopLogo || FORKI_LOGO_DATA_URL} class="logo" alt="" />
          {#if !kopLogo}<img src={AMBRILINDO_LOGO_DATA_URL} class="logo wide" alt="" />{/if}
          <div class="who">
            <div class="event">{eventName || kopNama}</div>
            <div class="when">{t("{title}{date} • Mulai {time} {timezone}", { title: title.title, date: title.date ? ` • ${title.date}` : "", time: clockText(day.startMin), timezone })}</div>
            <div class="when">{t("{bouts} partai • {athletes} peserta{teams} • Selesai ±{time}", { bouts: tatami.totalMatches, athletes: tatami.totalEntries, teams: tatami.totalTeams ? ` ${t("+ {n} tim", { n: tatami.totalTeams })}` : "", time: clockText(tatami.endMin) })}</div>
          </div>
          <div class="number">{t("TATAMI {number}", { number: tatami.tatamiNumber })}</div>
        </div>
        {#if draft}<div class="draft">{t("DRAF, BELUM LOLOS PEMERIKSAAN")}</div>{/if}
        <table>
          <thead>
            <tr>
              <th class="no">{t("No")}</th><th class="jam">{t("Jam")}</th><th class="lama">{t("Lama")}</th><th>{t("Nomor tanding", { ctx: "satu" })}</th><th class="psrt">{t("Peserta")}</th><th class="prt">{t("Partai")}</th><th class="cek">{t("Panggil")}</th
              ><th class="tulis">{t("Mulai", { ctx: "jam" })}</th><th class="tulis">{t("Selesai", { ctx: "jam" })}</th>
            </tr>
          </thead>
          <tbody>
            {#each lines(day, tatami.items) as line}
              {#if "bar" in line}
                <tr class="bar" class:rest={line.rest}><td colspan="9">{line.bar}</td></tr>
              {:else}
                {@const c = line.item}
                <tr class={rowTone(c)}>
                  <td class="no">#{c.sequenceNo}</td>
                  <td class="jam">{c.startTime}</td>
                  <td class="lama">{c.durationMinutes}m</td>
                  <td class="kelas"
                    >{#if c.gender}<b class="pill {c.gender === 'PUTRA' ? 'pa' : 'pi'}">{c.gender === "PUTRA" ? t("PA") : t("PI")}</b>{/if} {rosterTitle(c, merged)}</td
                  >
                  <td class="psrt">{c.entryCount > 0 ? (c.entryUnit === "TIM" ? t("{n} tim", { n: c.entryCount }) : c.entryCount) : ""}</td>
                  <td class="prt">{c.matchCount || ""}</td>
                  <td class="cek"><span></span></td>
                  <td class="tulis"><span></span></td>
                  <td class="tulis"><span></span></td>
                </tr>
              {/if}
            {/each}
          </tbody>
        </table>
      </div>
    {/snippet}
    {@render frame(content, i)}
  {/each}
</div>

<style>
  .tatami-page {
    --fs: 16px;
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
  .tatami-page * {
    box-sizing: border-box;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 10px;
    padding-bottom: 6px;
  }
  .logo {
    height: 46px;
    max-width: 60px;
    object-fit: contain;
  }
  .logo.wide {
    height: 22px;
    max-width: 90px;
  }
  .who {
    flex: 1;
    min-width: 0;
  }
  .event {
    font-size: 17px;
    font-weight: 800;
    line-height: 1.15;
    text-transform: uppercase;
  }
  .when {
    margin-top: 1px;
    font-size: 13.4px;
    font-weight: 600;
  }
  .number {
    padding: 6px 14px;
    border-radius: 6px;
    background: #0f172a;
    color: #fff;
    font-size: 26px;
    font-weight: 800;
    white-space: nowrap;
  }
  .draft {
    margin-bottom: 6px;
    padding: 4px;
    border: 2px solid #b91c1c;
    color: #b91c1c;
    font-size: 14px;
    font-weight: 800;
    text-align: center;
  }
  table {
    width: 100%;
    border-collapse: collapse;
    table-layout: fixed;
    border: 1px solid #334155;
  }
  tr {
    break-inside: avoid;
    page-break-inside: avoid;
  }
  th {
    padding: 4px 3px;
    background: #0f172a;
    color: #fff;
    font-size: 11.5px;
    font-weight: 700;
    text-align: center;
  }
  td {
    padding: 0.28em 4px;
    border: 1px solid #94a3b8;
    font-weight: 600;
    text-align: center;
    font-variant-numeric: tabular-nums;
  }
  th:nth-child(4),
  td.kelas {
    text-align: left;
  }
  .no {
    width: 40px;
  }
  .jam {
    width: 54px;
  }
  td.jam {
    font-weight: 800;
  }
  .lama {
    width: 48px;
  }
  .psrt {
    width: 54px;
  }
  .prt {
    width: 34px;
  }
  .cek {
    width: 50px;
  }
  .tulis {
    width: 56px;
  }
  td.cek span {
    display: inline-block;
    width: 1em;
    height: 1em;
    border: 1.5px solid #0f172a;
    vertical-align: middle;
  }
  td.tulis span {
    display: block;
    height: 1em;
    border-bottom: 1px solid #0f172a;
  }
  tr.fes td.no {
    border-left: 4px solid #16a34a;
  }
  tr.kata td.no {
    border-left: 4px solid #2563eb;
  }
  tr.kum td.no {
    border-left: 4px solid #dc2626;
  }
  tr.bar td {
    padding: 0.16em 6px;
    background: #e2e8f0;
    font-size: 0.86em;
    font-weight: 800;
    text-align: left;
  }
  tr.bar.rest td {
    padding: 0.3em 6px;
    background: #fde68a;
    text-align: center;
  }
  .pill {
    display: inline-block;
    padding: 0 0.3em;
    border-radius: 2px;
    font-size: 0.8em;
    font-weight: 800;
    color: #fff;
  }
  .pill.pa {
    background: #172554;
  }
  .pill.pi {
    background: #86198f;
  }
</style>
