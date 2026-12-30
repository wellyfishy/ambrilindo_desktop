<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import { flip } from "svelte/animate";
  import Segmented from "./Segmented.svelte";
  import { reason } from "$lib/eventData.svelte";
  import { forfeitLabel } from "$lib/kumiteRules";
  import { isCalm, pop } from "$lib/motion";
  import type { DetailBaganItem, RoundRobinAthleteStanding, RoundRobinData } from "$lib/types";

  interface Props {
    data: RoundRobinData;
    matches: DetailBaganItem[];
    /** Printed above the sheet */
    eventName?: string;
    isDarkMode?: boolean;
    resolveTatamiNumber: (assignedTatamiId: number | null) => number | string;
    onOpenMatch: (match: DetailBaganItem) => void;
    /** Saves the operator's order of athletes no rule separates (best first) */
    onDecideTie: (athleteIds: number[]) => Promise<void>;
  }

  let { data, matches, eventName = "", isDarkMode = false, resolveTatamiNumber, onOpenMatch, onDecideTie }: Props = $props();

  /** Minutes per bout including the changeover, as in the referee commission's workbook */
  const BOUT_MINUTES = { kumite: 5, kata: 10 };
  const WIN_REASON: Record<string, string> = $derived({
    normal: t("Skor"),
    "8_point": t("Selisih 8 poin"),
    senshu: "Senshu",
    hantei: "Hantei",
    hansoku: "Hansoku",
    kiken: "Kiken",
    shikkaku: "Shikkaku",
  });
  /** Places are cut into different medals after rank 1, 2 and 4 (3A and 3B are both bronze) */
  const MEDAL_CUTS = [1, 2, 4];

  let athleteCount = $derived(data.standings.length);
  let boutMinutes = $derived(data.is_kata ? BOUT_MINUTES.kata : BOUT_MINUTES.kumite);
  let nothingPlayed = $derived(data.finished_matches === 0);
  let hasPartialTechniques = $derived(
    !data.is_kata && data.standings.some((s) => s.technique_bouts < s.played)
  );

  function formatDuration(minutes: number): string {
    const h = Math.floor(minutes / 60);
    const m = minutes % 60;
    return [h ? t("{h} jam", { h }) : "", m || !h ? t("{m} menit", { m }) : ""].filter(Boolean).join(" ");
  }

  // One part at a time on the screen; paper always gets all of them.
  const PARTS = $derived([
    { value: "partai", label: t("Partai") },
    { value: "klasemen", label: t("Klasemen") },
    { value: "matriks", label: t("Pertemuan") },
  ]);
  let picked = $state<string | null>(null);
  let part = $derived(picked ?? (data.is_completed ? "klasemen" : "partai"));
  let from = $state(0);
  function show(next: string) {
    const at = (v: string) => PARTS.findIndex((p) => p.value === v);
    from = at(next) > at(part) ? 48 : -48;
    picked = next;
  }
  /** Rows and names travel to their new place. */
  const travel = () => ({ duration: isCalm() ? 0 : 320 });

  let facts = $derived([
    { label: t("Atlet"), value: String(athleteCount) },
    { label: t("Partai selesai"), value: `${data.finished_matches} / ${data.total_matches}`, paperOnly: true },
    { label: t("Putaran"), value: String(data.total_rounds) },
    { label: t("Partai per atlet"), value: String(Math.max(0, athleteCount - 1)) },
    { label: t("Perkiraan durasi ({boutMinutes} menit/partai)", { boutMinutes }), value: formatDuration(data.total_matches * boutMinutes) },
  ]);

  // ---- podium ----
  let podium = $derived.by(() => {
    const saved = [data.podium.j1, data.podium.j2, data.podium.j3a, data.podium.j3b];
    return [t("Juara 1"), t("Juara 2"), t("Juara 3A"), t("Juara 3B")].map((label, i) => {
      const tone = ["gold", "silver", "bronze", "bronze"][i];
      const badge = ["1", "2", "3A", "3B"][i];
      if (data.needs_tiebreak) return { label, tone, badge, name: t("Menunggu keputusan"), club: "" };
      if (data.is_completed) return { label, tone, badge, name: saved[i]?.name || "—", club: saved[i]?.contingent || "" };
      const leader = nothingPlayed ? undefined : data.standings[i];
      return { label, tone, badge, name: leader?.athlete_name || "—", club: leader ? club(leader) : "" };
    });
  });

  function club(s: RoundRobinAthleteStanding): string {
    return s.utusan_name || s.perguruan_name || "";
  }

  // ---- athletes no rule separates, on a medal place ----
  let medalTies = $derived.by(() => {
    if (!data.is_completed) return [];
    const groups = new Map<number, RoundRobinAthleteStanding[]>();
    for (const s of data.standings) {
      if (s.tie_group !== null) groups.set(s.tie_group, [...(groups.get(s.tie_group) ?? []), s]);
    }
    return [...groups.entries()]
      .map(([id, members]) => ({ id, members, decided: members.every((m) => m.tie_decided) }))
      .filter(({ members }) => MEDAL_CUTS.some((cut) => members[0].rank <= cut && members[members.length - 1].rank > cut));
  });

  let editingTie = $state<number | null>(null);
  let draftOrder = $state<number[]>([]);
  let isSavingTie = $state(false);
  let tieError = $state("");

  function editTie(id: number, members: RoundRobinAthleteStanding[]) {
    editingTie = id;
    draftOrder = members.map((m) => m.athlete_id);
    tieError = "";
  }

  function moveAthlete(index: number, by: -1 | 1) {
    const next = [...draftOrder];
    [next[index], next[index + by]] = [next[index + by], next[index]];
    draftOrder = next;
  }

  async function saveTie() {
    isSavingTie = true;
    tieError = "";
    try {
      await onDecideTie(draftOrder);
      editingTie = null;
    } catch (err) {
      tieError = t("Urutan belum tersimpan. {err}", { err: reason(err) });
    } finally {
      isSavingTie = false;
    }
  }

  function nameOf(id: number): string {
    return data.standings.find((s) => s.athlete_id === id)?.athlete_name || t("Atlet #{id}", { id });
  }

  // ---- tables ----
  function signed(n: number): string {
    return n > 0 ? `+${n}` : String(n);
  }

  /** "–" when no bout of this athlete has its techniques recorded */
  function technique(s: RoundRobinAthleteStanding, value: number): string {
    return s.technique_bouts === 0 && s.played > 0 ? "–" : String(value);
  }

  /** "AKA 4, AO 4": the belts in playing order, with the number of bouts in a row */
  function beltOrder(belts: string[]): string {
    const runs: { belt: string; count: number }[] = [];
    for (const belt of belts) {
      const last = runs[runs.length - 1];
      if (last?.belt === belt) last.count++;
      else runs.push({ belt, count: 1 });
    }
    return runs.map((r) => `${r.belt} ${r.count}`).join(", ");
  }

  const RESULT = $derived({
    W: { mark: "✔", label: t("menang") },
    L: { mark: "✖", label: t("kalah") },
    D: { mark: "=", label: t("seri") },
  } as const);

  let matchById = $derived(new Map(matches.map((m) => [m.id, m])));
  function openById(id: number | null) {
    const m = id === null ? undefined : matchById.get(id);
    if (m) onOpenMatch(m);
  }

  let rounds = $derived.by(() => {
    const byRound = new Map<number, { match: DetailBaganItem; number: number }[]>();
    matches.forEach((match, i) => {
      const r = match.round ?? 1;
      byRound.set(r, [...(byRound.get(r) ?? []), { match, number: i + 1 }]);
    });
    return [...byRound.entries()].map(([round, bouts]) => {
      const fighting = new Set(bouts.flatMap(({ match }) => [match.atlet1_id, match.atlet2_id]));
      return { round, bouts, resting: data.standings.filter((s) => !fighting.has(s.athlete_id)).map((s) => s.athlete_name) };
    });
  });

  function resultText(m: DetailBaganItem): string {
    if (!m.selesai) return m.assigned_tatami_id ? t("Tatami {number}", { number: resolveTatamiNumber(m.assigned_tatami_id) }) : t("Belum main");
    if (m.pemenang !== "1" && m.pemenang !== "2") return t("Seri (hikiwake)");
    return `${m.pemenang === "1" ? "AKA" : "AO"} · ${WIN_REASON[m.win_reason || "normal"] ?? t("Skor")}`;
  }
</script>

<div class="rr" class:dark={isDarkMode} style="--from: {from}px">
  <h2 class="print-title">{data.nama_bagan}{#if eventName}<small>{eventName}</small>{/if}</h2>
  <div class="top">
  <div class="no-print"><Segmented label={t("Bagian")} options={PARTS} value={part} onpick={show} /></div>
  <dl class="facts">
    {#each facts as fact}
      <div class:paper-only={fact.paperOnly}>
        <dt>{fact.label}</dt>
        <dd>{fact.value}</dd>
      </div>
    {/each}
  </dl>
  </div>

  {#each medalTies as tie (tie.id)}
    <section class="tie no-print" class:decided={tie.decided} aria-label={t("Atlet dengan hasil sama")}>
      {#if editingTie === tie.id}
        <h3>{t("Urutkan peringkat {a} sampai {b}", { a: tie.members[0].rank, b: tie.members[tie.members.length - 1].rank })}</h3>
        <p>{t("Susun dari yang terbaik, sesuai keputusan wasit (hantei atau partai tambahan).")}</p>
        <ol>
          {#each draftOrder as id, i (id)}
            <li animate:flip={travel()}>
              <span class="tie-rank">{tie.members[0].rank + i}</span>
              <span class="tie-name">{nameOf(id)}</span>
              <button type="button" onclick={() => moveAthlete(i, -1)} disabled={i === 0 || isSavingTie} aria-label={t("Naikkan {id}", { id: nameOf(id) })}><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M5 15l7-7 7 7" /></svg></button>
              <button type="button" onclick={() => moveAthlete(i, 1)} disabled={i === draftOrder.length - 1 || isSavingTie} aria-label={t("Turunkan {id}", { id: nameOf(id) })}><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M19 9l-7 7-7-7" /></svg></button>
            </li>
          {/each}
        </ol>
        {#if tieError}<p class="tie-error" role="alert">{tieError}</p>{/if}
        <div class="tie-actions">
          <button type="button" class="primary {isSavingTie ? 'working' : ''}" onclick={saveTie} disabled={isSavingTie}>{#key isSavingTie}<span in:pop class="relative inline-block">{isSavingTie ? t("Menyimpan…") : t("Simpan urutan")}</span>{/key}</button>
          <button type="button" onclick={() => (editingTie = null)} disabled={isSavingTie}>{t("Batal")}</button>
        </div>
      {:else}
        <div class="tie-summary">
          <div>
            <h3>{tie.decided ? t("Urutan ditentukan manual") : t("Juara belum bisa ditetapkan")}</h3>
            <p>
              {tie.members.map((m) => m.athlete_name).join(", ")}
              {tie.decided ? "" : t("masih sama kuat di semua hitungan.")}
            </p>
          </div>
          <button type="button" class:primary={!tie.decided} onclick={() => editTie(tie.id, tie.members)}>
            {tie.decided ? t("Ubah urutan") : t("Tentukan urutan")}
          </button>
        </div>
      {/if}
    </section>
  {/each}

  <section class="podium pane" data-off={part !== "klasemen" || undefined} aria-label={data.is_completed ? t("Juara") : t("Posisi sementara")}>
    {#each podium as place}
      <div class="place {place.tone}">
        <span class="badge" aria-hidden="true">{place.badge}</span>
        <div>
          <div class="place-label">{place.label}{data.is_completed ? "" : " (sementara)"}</div>
          <div class="place-name" title={place.name}>{place.name}</div>
          <div class="place-club">{place.club}</div>
        </div>
      </div>
    {/each}
  </section>

  <section class="card pane" data-off={part !== "klasemen" || undefined}>
    <div class="card-head">
      <h3>{data.is_completed ? t("Klasemen akhir") : t("Klasemen sementara")}</h3>
      <span>{data.is_kata ? t("Menang 3 poin, kalah 0") : t("Menang 3 poin, seri 1, seri 0 – 0 dan kalah 0")}</span>
    </div>
    <div class="scroll">
      <table class="standings">
        <thead>
          <tr>
            <th rowspan="2" scope="col">{t("Pos")}</th>
            <th rowspan="2" scope="col" class="left">{t("Atlet", { ctx: "satu" })}</th>
            <th rowspan="2" scope="col">{t("Main")}</th>
            <th rowspan="2" scope="col">{t("Menang")}</th>
            {#if !data.is_kata}<th rowspan="2" scope="col">{t("Seri")}</th>{/if}
            <th rowspan="2" scope="col">{t("Kalah")}</th>
            <th rowspan="2" scope="col" class="points">{t("Poin")}</th>
            <th rowspan="2" scope="col" title={t("Poin dari pertemuan dengan atlet yang poinnya sama")}>{t("Head-to-head")}</th>
            {#if data.is_kata}
              <th rowspan="2" scope="col">{t("Suara juri")}</th>
            {:else}
              <th colspan="4" scope="colgroup" class="group">{t("Skor didapat")}</th>
              <th colspan="4" scope="colgroup" class="group">{t("Skor lawan")}</th>
              <th rowspan="2" scope="col" class="group">{t("Selisih")}</th>
            {/if}
            <th rowspan="2" scope="col">{t("Ganti sabuk")}</th>
          </tr>
          <tr>
            {#if !data.is_kata}
              {#each [0, 1] as _}
                <th scope="col" class="group">{t("Total")}</th>
                <th scope="col">{t("Yuko")}</th>
                <th scope="col">{t("Waza-ari")}</th>
                <th scope="col">{t("Ippon")}</th>
              {/each}
            {/if}
          </tr>
        </thead>
        <tbody>
          {#each data.standings as s (s.athlete_id)}
            <tr animate:flip={travel()}>
              <td class="rank">{s.rank}</td>
              <th scope="row" class="left athlete">
                <span>{s.athlete_name}</span>
                <small>{club(s)}</small>
              </th>
              <td>{s.played}</td>
              <td>{s.won}</td>
              {#if !data.is_kata}<td>{s.drawn}</td>{/if}
              <td>{s.lost}</td>
              <td class="points">{s.standings_points}</td>
              <td>{s.head_to_head}</td>
              {#if data.is_kata}
                <td>{s.points_for}</td>
              {:else}
                <td class="group strong">{s.points_for}</td>
                <td>{technique(s, s.yuko_for)}</td>
                <td>{technique(s, s.waza_for)}</td>
                <td>{technique(s, s.ippon_for)}</td>
                <td class="group strong">{s.points_against}</td>
                <td>{technique(s, s.yuko_against)}</td>
                <td>{technique(s, s.waza_against)}</td>
                <td>{technique(s, s.ippon_against)}</td>
                <td class="group">{signed(s.points_diff)}</td>
              {/if}
              <td class="belts">
                {s.belt_changes}
                <small>{beltOrder(s.belt_sequence)}</small>
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
    <footer>
      {#if data.is_kata}
        {t("Kalau poinnya sama: head-to-head, lalu total suara juri. Kalau masih sama, urutannya ditentukan manual.")}
      {:else}
        {t("Kalau poinnya sama: head-to-head, skor didapat terbanyak, skor lawan paling sedikit, lalu ippon terbanyak. Kalau masih sama, urutannya ditentukan manual.")}
      {/if}
      {#if hasPartialTechniques}
        <br />{t("Yuko, waza-ari, dan ippon hanya dihitung dari partai yang dinilai lewat panel skor.")}
      {/if}
    </footer>
  </section>

  <section class="card pane" data-off={part !== "matriks" || undefined}>
    <div class="card-head">
      <h3>{t("Hasil pertemuan")}</h3>
      <span>{t("Skor atlet di baris ditulis lebih dulu")}</span>
    </div>
    <div class="scroll">
      <table class="matrix">
        <thead>
          <tr>
            <th scope="col" class="left">{t("Atlet", { ctx: "satu" })}</th>
            {#each data.standings as s (s.athlete_id)}
              <th scope="col" title={s.athlete_name}><span class="col-rank">{s.rank}</span><span class="col-name">{s.athlete_name}</span></th>
            {/each}
          </tr>
        </thead>
        <tbody>
          {#each data.matrix_rows as row, r (data.standings[r]?.athlete_id ?? r)}
            {@const athlete = data.standings[r]}
            <tr>
              <th scope="row" class="left athlete" title={athlete?.athlete_name}><b>{athlete?.rank}</b> <span>{athlete?.athlete_name}</span></th>
              {#each row as cell}
                {@const result = cell.row_result ? RESULT[cell.row_result as keyof typeof RESULT] : null}
                <td class:self={cell.is_self}>
                  {#if cell.match_id}
                    <button
                      type="button"
                      class="cell {cell.row_result ?? 'open'}"
                      onclick={() => openById(cell.match_id)}
                      aria-label={t("Partai {no}, {name} ({belt}) lawan {opponent}{result}", { no: cell.bout_number, name: athlete?.athlete_name, belt: cell.row_belt, opponent: nameOf(cell.col_athlete_id), result: result
                        ? t(": {label} {a} - {b}, {n} poin", { label: result.label, a: cell.row_score || 0, b: cell.col_score || 0, n: cell.row_points })
                        : t(", belum main") })}
                    >
                      {#if result}
                        <span class="score"><i>{result.mark}</i> {cell.row_score || 0} - {cell.col_score || 0}</span>
                        <span class="sub">{t("P{no} {belt} · {n} poin", { no: cell.bout_number, belt: cell.row_belt, n: cell.row_points })}</span>
                      {:else}
                        <span class="score">P{cell.bout_number}</span>
                        <span class="sub">{cell.row_belt}</span>
                      {/if}
                    </button>
                  {/if}
                </td>
              {/each}
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  </section>

  <section class="card pane" data-off={part !== "partai" || undefined}>
    <div class="card-head paper-only">
      <h3>{t("Urutan partai")}</h3>
    </div>
    <div class="rounds">
      {#each rounds as { round, bouts, resting } (round)}
        <div class="round">
          <h4>{t("Putaran {round}", { round })}{#if resting.length}<small>{t("Istirahat: {names}", { names: resting.join(", ") })}</small>{/if}</h4>
          {#each bouts as { match: m, number } (m.id)}
            <button type="button" class="bout" onclick={() => onOpenMatch(m)}>
              <span class="bout-no">P{number}</span>
              <span class="corners">
                <span class="corner aka" class:won={m.selesai && m.pemenang === "1"}>
                  <span class="name">{m.atlet1_nama || t("Atlet #{id}", { id: m.atlet1_id })}</span>{#if forfeitLabel(m, "1")}<em class="forfeit">{forfeitLabel(m, "1")}</em>{/if}<b>{m.selesai ? m.score1 || 0 : ""}</b>
                </span>
                <span class="corner ao" class:won={m.selesai && m.pemenang === "2"}>
                  <span class="name">{m.atlet2_nama || t("Atlet #{id}", { id: m.atlet2_id })}</span>{#if forfeitLabel(m, "2")}<em class="forfeit">{forfeitLabel(m, "2")}</em>{/if}<b>{m.selesai ? m.score2 || 0 : ""}</b>
                </span>
              </span>
              <span class="bout-result">{resultText(m)}</span>
            </button>
          {/each}
        </div>
      {/each}
    </div>
  </section>
</div>

<style>
  .rr {
    --surface: #ffffff;
    --surface-2: #f1f5f9;
    --line: #e2e8f0;
    --text: #0f172a;
    --muted: #526077;
    --accent: #b45309;
    --accent-soft: #fef3c7;
    --win: #166534;
    --win-soft: #dcfce7;
    --loss: #b91c1c;
    --loss-soft: #fee2e2;
    --aka: #dc2626;
    --ao: #2563eb;
    display: flex;
    flex-direction: column;
    gap: 16px;
    padding: 16px;
    color: var(--text);
    font-size: 13px;
  }
  .rr.dark {
    --surface: #181a20;
    --surface-2: #20232b;
    --line: rgb(255 255 255 / 0.1);
    --text: #f4f4f5;
    --muted: #a1a1aa;
    --accent: #fbbf24;
    --accent-soft: rgb(245 158 11 / 0.13);
    --win: #86efac;
    --win-soft: rgb(34 197 94 / 0.16);
    --loss: #fca5a5;
    --loss-soft: rgb(239 68 68 / 0.16);
    --aka: #ef4444;
    --ao: #3b82f6;
  }

  .print-title {
    display: none;
    font-size: 16px;
    font-weight: 700;
  }
  .print-title small {
    display: block;
    font-size: 11px;
    font-weight: 400;
  }

  .facts {
    display: flex;
    flex-wrap: wrap;
    gap: 6px 28px;
  }
  .facts dt {
    color: var(--muted);
    font-size: 12px;
  }
  .facts dd {
    font-size: 16px;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }

  .tie {
    border: 1px solid var(--accent);
    background: var(--accent-soft);
    border-radius: 12px;
    padding: 12px 16px;
  }
  .tie.decided {
    border-color: var(--line);
    background: var(--surface);
  }
  .tie h3 {
    font-weight: 700;
  }
  .tie-summary,
  .tie-actions,
  .tie li {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .tie-summary {
    justify-content: space-between;
    gap: 16px;
  }
  .tie ol {
    margin: 10px 0;
    max-width: 460px;
  }
  .tie li {
    padding: 4px 0;
  }
  .tie-rank {
    width: 24px;
    font-weight: 700;
    text-align: center;
  }
  .tie-name {
    flex: 1;
    min-width: 0;
  }
  .tie-error {
    color: var(--loss);
    margin-bottom: 8px;
  }
  .tie button {
    min-height: 44px;
    min-width: 44px;
    padding: 0 12px;
    border-radius: 8px;
    border: 1px solid var(--line);
    background: var(--surface);
    color: var(--text);
    font-weight: 600;
    white-space: nowrap;
  }
  .tie button.primary {
    background: #f59e0b;
    border-color: #f59e0b;
    color: #1c1917;
  }
  .tie button:disabled {
    opacity: 0.45;
  }

  .podium {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(200px, 1fr));
    gap: 12px;
  }
  .place {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
    padding: 12px;
    border: 1px solid var(--line);
    border-radius: 12px;
    background: var(--surface);
  }
  .place > div {
    min-width: 0;
  }
  .badge {
    display: grid;
    place-items: center;
    flex: none;
    width: 38px;
    height: 38px;
    border-radius: 50%;
    font-weight: 800;
    color: #1c1917;
  }
  .gold .badge {
    background: #fbbf24;
  }
  .silver .badge {
    background: #cbd5e1;
  }
  .bronze .badge {
    background: #d9955b;
  }
  .place-label,
  .place-club {
    color: var(--muted);
    font-size: 12px;
  }
  .place-name {
    font-weight: 700;
  }
  .place-name,
  .place-club {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .card {
    border: 1px solid var(--line);
    border-radius: 12px;
    background: var(--surface);
    overflow: hidden;
  }
  .card-head {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: baseline;
    gap: 4px 16px;
    padding: 12px 16px;
    border-bottom: 1px solid var(--line);
  }
  .card h3 {
    font-size: 14px;
    font-weight: 700;
  }
  .card-head span,
  .card > footer {
    color: var(--muted);
    font-size: 12px;
  }
  .card > footer {
    padding: 10px 16px;
    border-top: 1px solid var(--line);
    line-height: 1.5;
  }
  .scroll {
    overflow-x: auto;
  }

  table {
    width: 100%;
    border-collapse: collapse;
    font-variant-numeric: tabular-nums;
  }
  thead th {
    background: var(--surface-2);
    color: var(--muted);
    font-size: 12px;
    font-weight: 600;
    line-height: 1.25;
  }
  th,
  td {
    padding: 8px;
    text-align: center;
  }
  .left {
    text-align: left;
  }
  .standings tbody tr {
    border-top: 1px solid var(--line);
  }
  .standings .group {
    border-left: 1px solid var(--line);
  }
  .standings .points {
    font-weight: 800;
    color: var(--accent);
    background: var(--accent-soft);
  }
  .rank,
  .strong {
    font-weight: 700;
  }
  .standings .athlete {
    min-width: 170px;
    font-weight: 600;
  }
  .standings .athlete span,
  .standings .athlete small {
    display: block;
  }
  .standings .athlete small,
  .standings .belts small {
    display: block;
    color: var(--muted);
    font-size: 12px;
    font-weight: 400;
  }

  .matrix th,
  .matrix td {
    border: 1px solid var(--line);
  }
  .matrix thead th {
    min-width: 108px;
    max-width: 120px;
  }
  .col-rank,
  .col-name {
    display: block;
  }
  .col-rank,
  .matrix .athlete b {
    color: var(--accent);
  }
  .col-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 500;
  }
  .matrix .athlete {
    min-width: 150px;
    max-width: 220px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 600;
  }
  .matrix td {
    padding: 3px;
  }
  .matrix td.self {
    background: var(--surface-2);
  }
  .cell {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    width: 100%;
    min-height: 44px;
    border-radius: 6px;
    background: var(--surface-2);
    color: var(--muted);
    white-space: nowrap;
  }
  .cell .score {
    font-weight: 700;
  }
  .cell .score i {
    font-style: normal;
  }
  .cell .sub {
    font-size: 12px;
  }
  .cell.W {
    background: var(--win-soft);
    color: var(--win);
  }
  .cell.L {
    background: var(--loss-soft);
    color: var(--loss);
  }
  .cell.D {
    color: var(--text);
  }

  .rounds {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(300px, 1fr));
    gap: 20px;
    padding: 16px;
  }
  .round {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }
  .round h4 {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: 12px;
    font-weight: 700;
  }
  .round h4 {
    white-space: nowrap;
  }
  .round h4 small {
    white-space: normal;
    color: var(--muted);
    font-size: 12px;
    font-weight: 400;
    text-align: right;
  }
  .bout {
    display: grid;
    grid-template-columns: 32px minmax(0, 1fr);
    column-gap: 8px;
    align-items: center;
    padding: 8px 10px;
    border: 1px solid var(--line);
    border-radius: 8px;
    text-align: left;
  }
  .bout-no {
    font-weight: 700;
    color: var(--accent);
  }
  .corner {
    display: flex;
    justify-content: space-between;
    gap: 8px;
    padding-left: 8px;
    border-left: 3px solid var(--aka);
    line-height: 1.6;
  }
  .corner.ao {
    border-left-color: var(--ao);
  }
  .corner .name {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .corner .forfeit {
    color: #b91c1c;
    font-size: 11px;
    font-style: normal;
    font-weight: 700;
  }
  .rr.dark .corner .forfeit {
    color: #fca5a5;
  }
  .corner.won {
    font-weight: 700;
  }
  .bout-result {
    grid-column: 2;
    margin-top: 4px;
    color: var(--muted);
    font-size: 12px;
  }

  .cell,
  .bout,
  .tie button:not(:disabled) {
    cursor: pointer;
  }
  .cell:hover,
  .bout:hover {
    box-shadow: 0 0 0 1px var(--accent);
  }
  .rr button:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }

  /* Screen only: the print is this same page, complete. */
  .top {
    display: contents;
  }
  @media screen {
    .top {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: 12px 32px;
    }
    .pane[data-off],
    .paper-only {
      display: none;
    }
    .tie svg {
      width: 18px;
      height: 18px;
      margin: auto;
    }
    .corner.won .name,
    .corner.won b {
      color: var(--win);
    }
  }
  @media screen and (prefers-reduced-motion: no-preference) {
    .pane {
      animation: pane-in 300ms cubic-bezier(0.2, 1.2, 0.35, 1);
    }
  }
  @keyframes pane-in {
    from {
      opacity: 0;
      translate: var(--from) 0;
    }
  }

  @media print {
    .rr {
      gap: 8px;
      padding: 0;
      font-size: 10px;
      print-color-adjust: exact;
      -webkit-print-color-adjust: exact;
    }
    th,
    td {
      padding: 3px 4px;
    }
    thead th,
    .card-head span,
    .card > footer,
    .cell .sub,
    .bout-result,
    .place-label,
    .place-club,
    .facts dt,
    .round h4 small,
    .standings .athlete small,
    .standings .belts small {
      font-size: 9px;
    }
    .scroll {
      overflow: visible;
    }
    .card,
    .round,
    tr {
      break-inside: avoid;
    }
    .podium {
      grid-template-columns: repeat(4, 1fr);
    }
    .place {
      padding: 6px 8px;
    }
    /* app.css hides every button on paper; these carry the results */
    .cell {
      display: flex !important;
      min-height: 26px;
    }
    .bout {
      display: grid !important;
    }
    .print-title {
      display: block;
    }
    .matrix thead th {
      min-width: 0;
      max-width: 70px;
    }
    .matrix .athlete {
      min-width: 110px;
    }
    .rounds {
      grid-template-columns: repeat(3, 1fr);
      gap: 10px;
      padding: 8px;
    }
    .bout {
      padding: 3px 6px;
    }
    .card:last-child {
      break-inside: auto;
    }
    .belts small {
      white-space: nowrap;
    }
  }
</style>
