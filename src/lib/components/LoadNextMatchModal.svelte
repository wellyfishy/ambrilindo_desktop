<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import { reason } from "$lib/eventData.svelte";
  import { onMount } from "svelte";
  import { invoke } from "$lib/api_client";
  import { isAsking } from "$lib/ask.svelte";
  import { deriveBracketMeta, elimRoundsOf, getRoundTitle } from "$lib/bracket_layout";
  import { canOpenDiscipline, disciplineOf, license } from "$lib/license.svelte";
  import { resolveMediaLogos } from "$lib/media_helper";
  import {
    extractDayOptions,
    extractTatamiOptions,
    filterBagansBySchedule,
    resolveDefaultBaganFilter,
    type DayFilterValue,
    type TatamiFilterValue,
  } from "$lib/baganFilter";
  import {
    buildOtherBaganScanCandidates,
    isBaganCompleted,
    sortOtherBagansByTatamiOrder,
  } from "$lib/loadNextMatchHelpers";
  import type { BaganItem, BracketGroup, DetailBaganItem } from "$lib/types";

  export interface ProjectedWinnerAthlete {
    id: number;
    nama: string;
    kontingen: string | null;
    logo: string | null;
    is_priority?: boolean | null;
  }

  interface ProjectedDetailBagan extends DetailBaganItem {
    /** Marks which side ("1" = AKA, "2" = AO) was projected from the unsaved current match winner. */
    _projectedSide?: "1" | "2" | null;
  }

  interface SelectedCandidate {
    match: ProjectedDetailBagan;
    baganId: number;
    baganName: string;
    baganInfo: BaganItem | null;
    allInBagan: ProjectedDetailBagan[];
    fromOtherBagan: boolean;
  }

  interface Props {
    eventId: number | null;
    currentBaganId: number;
    currentBaganName: string;
    currentBaganInfo: BaganItem | null;
    /** Parent detail_bagan id (for team matches, pass parent_match_id). */
    currentMatchId: number;
    currentRound: number;
    currentUrutan: number;
    tatamiNumber: number;
    hostUrl?: string;
    /** True when the current match is already saved as finished in DB (no save needed before switching). */
    isCurrentSavedFinished: boolean;
    /** True when current match is a Kumite Beregu (team match) not yet finalized via Selesaikan Beregu. */
    isTeamUnfinished?: boolean;
    /** True when the current non-team match is completely untouched (0-0, no timer/penalties/winner). */
    isCurrentUntouched?: boolean;
    /** Current match summary for the unfinished warning banner. */
    currentSummary?: {
      akaName: string;
      aoName: string;
      scoreText: string;
      teamScoreText?: string;
      detectedWinnerSide: string; // "1" | "2" | "3" | ""
    };
    /** Projected winner athlete from the live Control Panel screen (when unsaved and winner is known). */
    projectedWinner?: ProjectedWinnerAthlete | null;
    isSubmitting?: boolean;
    onConfirm: (targetMatchId: number, targetBaganId: number, saveFirst: boolean) => Promise<void> | void;
    onClose: () => void;
  }

  let {
    eventId,
    currentBaganId,
    currentBaganName,
    currentBaganInfo,
    currentMatchId,
    currentRound,
    currentUrutan,
    tatamiNumber,
    hostUrl = "",
    isCurrentSavedFinished,
    isTeamUnfinished = false,
    isCurrentUntouched = false,
    currentSummary = undefined,
    projectedWinner = null,
    isSubmitting = false,
    onConfirm,
    onClose,
  }: Props = $props();

  let activeTab = $state<"current" | "other">("current");
  let showFinishedInCurrent = $state(false);
  let showFinishedInOther = $state(false);
  let otherDayId = $state<DayFilterValue>("all");
  let otherTatami = $state<TatamiFilterValue>("all");
  let searchQuery = $state("");

  let isLoading = $state(true);
  let loadError = $state<string | null>(null);
  let rawCurrentMatches = $state<DetailBaganItem[]>([]);
  let allBagans = $state<BaganItem[]>([]);
  let bracketGroups = $state<BracketGroup[]>([]);
  let tatamiBaganOrder = $state<number[]>([]);

  let baganMatchesCache = $state<Record<number, DetailBaganItem[]>>({});
  let loadingBaganId = $state<number | null>(null);
  let expandedBaganId = $state<number | null>(null);
  let logoMap = $state<Record<string, string>>({});

  /** Currently selected match shown in the Player Preview card before confirming. */
  let selected = $state<SelectedCandidate | null>(null);

  /** Mirrors `pool_slot_of` / `pool_final_target` / `live_next_target` in `src-tauri/src/db.rs`. */
  function resolvePoolSlot(bInfo: BaganItem | null, bName: string): { poolIdx: number; poolCount: number } | null {
    if (!bInfo) return null;
    if (bInfo.bagan_kind && bInfo.bagan_kind !== "pool") return null;
    if (bInfo.bagan_kind === "pool" && bInfo.pool_index != null) {
      return { poolIdx: bInfo.pool_index, poolCount: bInfo.pool >= 4 ? 4 : 2 };
    }
    const upper = (bName || bInfo.nama_bagan || "").toUpperCase().trim();
    if (upper.includes("REFERCHANGE") || upper.includes("REPECHAGE") || upper.includes("FESTIVAL")) return null;
    if (bInfo.pool === 0 || upper.endsWith("FINAL")) return null;
    const at = upper.lastIndexOf("POOL ");
    if (at < 0) return null;
    const tok = upper.slice(at + 5).trim().split(/\s+/)[0] || "";
    const map: Record<string, number> = { A: 0, B: 1, C: 2, D: 3, "1": 0, "2": 1, "3": 2, "4": 3 };
    const idx = map[tok];
    if (idx === undefined) return null;
    if (bInfo.pool === 4) return { poolIdx: idx, poolCount: 4 };
    if (bInfo.pool === 2 && idx < 2) return { poolIdx: idx, poolCount: 2 };
    if (idx >= 2) return { poolIdx: idx, poolCount: 4 };
    return null;
  }

  /** Computes the exact `(targetBaganId, round, urutan, slot)` where the current match's winner advances. */
  let projectionTarget = $derived.by(() => {
    if (isCurrentSavedFinished || !projectedWinner || !currentBaganInfo) return null;

    const meta = deriveBracketMeta(
      currentBaganName || currentBaganInfo.nama_bagan || "",
      currentBaganInfo.pool,
      currentBaganInfo.bagan_kind,
      currentBaganInfo.round_robin
    );
    if (meta.isRoundRobinBagan) return null;

    const isFest =
      String(currentBaganInfo.kode || "").toUpperCase().startsWith("F") ||
      (currentBaganName || currentBaganInfo.nama_bagan || "").toUpperCase().includes("FESTIVAL");

    if (meta.isRepechageBagan) {
      return {
        baganId: currentBaganId,
        round: currentRound + 1,
        urutan: currentUrutan,
        slot: "1" as "1" | "2",
      };
    }

    if (isFest) {
      if (currentRound !== 1) return null;
      return {
        baganId: currentBaganId,
        round: 2,
        urutan: Math.floor((currentUrutan + 1) / 2),
        slot: (currentUrutan % 2 === 1 ? "1" : "2") as "1" | "2",
      };
    }

    const poolSlot = resolvePoolSlot(currentBaganInfo, currentBaganName);
    if (poolSlot && currentRound === 4) {
      // Pool winner enters the category's Final bagan
      const finalBagan = allBagans.find(
        (b) =>
          b.id !== currentBaganId &&
          b.nomor_tanding_id != null &&
          b.nomor_tanding_id === currentBaganInfo.nomor_tanding_id &&
          !b.round_robin &&
          (b.bagan_kind === "final" ||
            (!b.bagan_kind && (b.pool === 0 || (b.nama_bagan || "").toUpperCase().endsWith("FINAL")))) &&
          b.bagan_kind !== "repechage" &&
          !/REFERCHANGE|REPECHAGE/i.test(b.nama_bagan || "")
      );
      if (!finalBagan) return null;
      return {
        baganId: finalBagan.id,
        round: poolSlot.poolCount >= 4 ? 3 : 4,
        urutan: Math.floor(poolSlot.poolIdx / 2) + 1,
        slot: (poolSlot.poolIdx % 2 === 0 ? "1" : "2") as "1" | "2",
      };
    }

    if (currentRound < 4) {
      return {
        baganId: currentBaganId,
        round: currentRound + 1,
        urutan: Math.floor((currentUrutan + 1) / 2),
        slot: (currentUrutan % 2 === 1 ? "1" : "2") as "1" | "2",
      };
    }

    return null;
  });

  function applyProjection(baganId: number, rows: DetailBaganItem[]): ProjectedDetailBagan[] {
    const tgt = projectionTarget;
    if (!tgt || tgt.baganId !== baganId || !projectedWinner) {
      return rows;
    }
    return rows.map((m) => {
      if (m.round !== tgt.round || m.urutan !== tgt.urutan) return m;
      if (tgt.slot === "1") {
        return {
          ...m,
          atlet1_id: projectedWinner.id,
          atlet1_nama: projectedWinner.nama,
          atlet1_kontingen: projectedWinner.kontingen,
          atlet1_logo: projectedWinner.logo,
          atlet1_is_priority: projectedWinner.is_priority ?? m.atlet1_is_priority,
          _projectedSide: "1",
        };
      }
      return {
        ...m,
        atlet2_id: projectedWinner.id,
        atlet2_nama: projectedWinner.nama,
        atlet2_kontingen: projectedWinner.kontingen,
        atlet2_logo: projectedWinner.logo,
        atlet2_is_priority: projectedWinner.is_priority ?? m.atlet2_is_priority,
        _projectedSide: "2",
      };
    });
  }

  let currentMatches = $derived(applyProjection(currentBaganId, rawCurrentMatches));

  function isPlayableBout(m: DetailBaganItem, allInBagan: DetailBaganItem[]): boolean {
    if (m.atlet1_id && m.atlet2_id) return true;
    if (
      m.round === 4 &&
      (!!m.atlet1_id || !!m.atlet2_id) &&
      !allInBagan.some((x) => x.atlet1_id && x.atlet2_id)
    ) {
      return true;
    }
    return false;
  }

  function formatRoundLabel(m: DetailBaganItem, bInfo: BaganItem | null, bName: string, list: DetailBaganItem[]): string {
    const r = m.round ?? 1;
    const isFest =
      String(bInfo?.kode || "").toUpperCase().startsWith("F") ||
      (bName || bInfo?.nama_bagan || "").toUpperCase().includes("FESTIVAL");
    const meta = deriveBracketMeta(bName || bInfo?.nama_bagan || "", bInfo?.pool, bInfo?.bagan_kind, bInfo?.round_robin);
    const elimRounds = elimRoundsOf(list);
    const maxRound = elimRounds.length > 0 ? elimRounds[elimRounds.length - 1][0] : r;

    if (meta.isRoundRobinBagan) return t("Round robin · babak {r}", { r });
    if (isFest) {
      if (maxRound >= 2) return r >= maxRound ? t("Final") : t("Semifinal");
      return t("Festival");
    }
    if (meta.isRepechageBagan) return r >= maxRound ? t("Final repechage") : t("Repechage babak {r}", { r });
    if ((meta.poolCount === 2 || meta.poolCount === 4) && !meta.isFinalBagan) {
      return getRoundTitle(meta, r, elimRounds.length || 4);
    }
    if (r === 4) return t("Final");
    if (r === 3) return t("Semifinal");
    if (r === 2) return t("Perempat final");
    return t("Babak {r}", { r });
  }

  function isBaganLocked(b: BaganItem): boolean {
    if (!license.status) return false;
    const isFest =
      String(b.kode || "").toUpperCase().startsWith("F") ||
      (b.nama_bagan || "").toUpperCase().includes("FESTIVAL");
    if (isFest) return false;
    const mod = disciplineOf(b.tipe_tanding, b.nama_bagan);
    return !canOpenDiscipline(mod);
  }

  let playableCurrentMatches = $derived(
    currentMatches.filter((m) => isPlayableBout(m, currentMatches))
  );

  let unplayedCurrentMatches = $derived(
    playableCurrentMatches.filter((m) => !m.selesai && m.id !== currentMatchId)
  );

  let displayedCurrentMatches = $derived(
    showFinishedInCurrent
      ? playableCurrentMatches
      : playableCurrentMatches.filter((m) => !m.selesai || m.id === currentMatchId)
  );

  function pickRecommendedInCurrent(matches: ProjectedDetailBagan[]): ProjectedDetailBagan | null {
    const unplayed = matches.filter((m) => isPlayableBout(m, matches) && !m.selesai && m.id !== currentMatchId);
    if (unplayed.length === 0) return null;
    const after = unplayed.find((m) => {
      const mr = m.round ?? 99;
      const mu = m.urutan ?? 999;
      return mr > currentRound || (mr === currentRound && mu > currentUrutan);
    });
    return after ?? unplayed[0];
  }

  let dayOptions = $derived(extractDayOptions(bracketGroups));
  let tatamiOptions = $derived(extractTatamiOptions(bracketGroups));
  let hasScheduleFilter = $derived(dayOptions.length > 0 || tatamiOptions.length > 0);

  let filteredOtherBagans = $derived.by(() => {
    const others = allBagans.filter((b) => b.id !== currentBaganId);
    let list = filterBagansBySchedule(others, bracketGroups, otherDayId, otherTatami);
    const q = searchQuery.trim().toLowerCase();
    if (q) {
      list = list.filter(
        (b) =>
          (b.nama_bagan || "").toLowerCase().includes(q) ||
          (b.kode || "").toLowerCase().includes(q)
      );
    }
    return sortOtherBagansByTatamiOrder(list, tatamiBaganOrder, currentBaganId);
  });

  async function resolveLogosFor(m: DetailBaganItem | null | undefined) {
    if (!m) return;
    const paths = [m.atlet1_logo, m.atlet2_logo].filter(Boolean) as string[];
    if (paths.length === 0) return;
    try {
      const resolved = await resolveMediaLogos(paths, hostUrl);
      logoMap = { ...logoMap, ...resolved };
    } catch {}
  }

  function selectCandidate(cand: SelectedCandidate) {
    selected = cand;
    void resolveLogosFor(cand.match);
  }

  async function loadBaganDetail(targetBaganId: number): Promise<DetailBaganItem[]> {
    if (baganMatchesCache[targetBaganId]) return baganMatchesCache[targetBaganId];
    loadingBaganId = targetBaganId;
    try {
      const rows = await invoke<DetailBaganItem[]>("get_detail_bagan", { baganId: targetBaganId });
      baganMatchesCache = { ...baganMatchesCache, [targetBaganId]: rows || [] };
      return rows || [];
    } catch {
      return [];
    } finally {
      if (loadingBaganId === targetBaganId) loadingBaganId = null;
    }
  }

  async function toggleExpandBagan(b: BaganItem) {
    if (isBaganLocked(b)) return;
    if (expandedBaganId === b.id) {
      expandedBaganId = null;
      return;
    }
    expandedBaganId = b.id;
    await loadBaganDetail(b.id);
  }

  let canSaveCurrent = $derived(
    isCurrentSavedFinished || (!isTeamUnfinished && !!currentSummary?.detectedWinnerSide)
  );
  let canSwitchWithoutSave = $derived(
    !isCurrentSavedFinished && !canSaveCurrent && isCurrentUntouched && !isTeamUnfinished
  );
  let canConfirm = $derived(!!selected && !isSubmitting && canSaveCurrent);
  let canConfirmWithoutSave = $derived(!!selected && !isSubmitting && canSwitchWithoutSave);

  async function handleConfirmClick() {
    if (!selected || !canConfirm) return;
    await onConfirm(selected.match.id, selected.baganId, !isCurrentSavedFinished);
  }

  async function handleSwitchWithoutSaveClick() {
    if (!selected || !canConfirmWithoutSave) return;
    await onConfirm(selected.match.id, selected.baganId, false);
  }

  function handleKeydown(e: KeyboardEvent) {
    if (e.key === "Escape" && !isSubmitting && !isAsking()) {
      e.stopPropagation();
      onClose();
    }
  }

  onMount(async () => {
    isLoading = true;
    loadError = null;
    try {
      const [freshCurrent, bagansList, groupsList] = await Promise.all([
        invoke<DetailBaganItem[]>("get_detail_bagan", { baganId: currentBaganId }).catch(() => []),
        eventId ? invoke<BaganItem[]>("get_bagans", { eventId }).catch(() => []) : Promise.resolve([]),
        eventId ? invoke<BracketGroup[]>("get_bracket_groups", { eventId }).catch(() => []) : Promise.resolve([]),
      ]);

      rawCurrentMatches = freshCurrent || [];
      allBagans = bagansList || [];
      bracketGroups = groupsList || [];

      const defaults = resolveDefaultBaganFilter(bracketGroups, { explicitTatami: tatamiNumber });
      otherDayId = defaults.dayId;
      otherTatami = defaults.tatami;

      const orderedIds: number[] = [];
      const seen = new Set<number>();
      for (const g of bracketGroups) {
        if (defaults.dayId !== "all" && g.day_id !== defaults.dayId) continue;
        if (Number(g.tatami_number) !== Number(tatamiNumber)) continue;
        for (const bid of g.bagan_ids || []) {
          if (!seen.has(bid)) {
            seen.add(bid);
            orderedIds.push(bid);
          }
        }
      }
      // Fallback to all days on this tatami if today has no matching schedule on this tatami
      if (orderedIds.length === 0) {
        for (const g of bracketGroups) {
          if (Number(g.tatami_number) !== Number(tatamiNumber)) continue;
          for (const bid of g.bagan_ids || []) {
            if (!seen.has(bid)) {
              seen.add(bid);
              orderedIds.push(bid);
            }
          }
        }
      }
      tatamiBaganOrder = orderedIds;

      // 1. Check current bagan (with unsaved winner projected into next round!)
      const projectedCurrent = applyProjection(currentBaganId, rawCurrentMatches);
      const recCurrent = pickRecommendedInCurrent(projectedCurrent);
      if (recCurrent) {
        selectCandidate({
          match: recCurrent,
          baganId: currentBaganId,
          baganName: currentBaganName || currentBaganInfo?.nama_bagan || t("Bagan #{id}", { id: currentBaganId }),
          baganInfo: currentBaganInfo,
          allInBagan: projectedCurrent,
          fromOtherBagan: false,
        });
      } else if (allBagans.length > 1) {
        // 2. Auto-switch to "Bagan Lain" when the current bagan has no remaining playable bouts.
        activeTab = "other";

        // Skip already-completed bagans when scanning candidates (keeping projected Final target first).
        const candidates = buildOtherBaganScanCandidates(
          allBagans,
          orderedIds,
          currentBaganId,
          projectionTarget?.baganId ?? null,
          isBaganLocked
        );

        for (const cand of candidates.slice(0, 6)) {
          const rawRows = await loadBaganDetail(cand.id);
          const projectedRows = applyProjection(cand.id, rawRows);
          const nextBout = projectedRows.find((m) => isPlayableBout(m, projectedRows) && !m.selesai);
          if (nextBout) {
            expandedBaganId = cand.id;
            selectCandidate({
              match: nextBout,
              baganId: cand.id,
              baganName: cand.nama_bagan || t("Bagan #{id}", { id: cand.id }),
              baganInfo: cand,
              allInBagan: projectedRows,
              fromOtherBagan: true,
            });
            break;
          }
        }
      }
    } catch (err: any) {
      loadError = reason(err);
    } finally {
      isLoading = false;
    }
  });
</script>

<svelte:window onkeydown={handleKeydown} />

<div
  class="fixed inset-0 z-[70] flex items-center justify-center p-4 bg-black/75 backdrop-blur-xs select-none font-sans"
  role="presentation"
  onmousedown={(e) => { if (e.target === e.currentTarget && !isSubmitting) onClose(); }}
>
  <div
    class="bg-[#181a20] border border-white/10 rounded-2xl w-full max-w-2xl max-h-[88vh] flex flex-col shadow-2xl overflow-hidden"
    role="dialog"
    aria-modal="true"
    aria-label={t("Partai berikutnya")}
  >
    <!-- Header -->
    <div class="px-5 py-3.5 border-b border-white/[0.08] flex items-center justify-between gap-3 shrink-0">
      <div class="flex items-center gap-2.5 min-w-0">
        <h3 class="text-base font-black text-white">{t("Partai berikutnya")}</h3>
        <span class="px-2 py-0.5 rounded text-[13px] leading-4 font-bold bg-amber-500/15 text-amber-300 border border-amber-500/30">
          {t("Tatami {number}", { number: tatamiNumber })}
        </span>
      </div>
      <button
        type="button"
        onclick={onClose}
        disabled={isSubmitting}
        aria-label={t("Tutup")}
        class="w-10 h-10 rounded-lg text-zinc-400 hover:text-white hover:bg-white/[0.08] flex items-center justify-center transition-colors cursor-pointer disabled:opacity-40"
      >
        <svg class="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2.2" d="M6 18L18 6M6 6l12 12" /></svg>
      </button>
    </div>

    <!-- Unfinished Match Warning Banner -->
    {#if !isCurrentSavedFinished}
      <div class="px-5 py-3 border-b shrink-0 {canSaveCurrent ? 'bg-amber-500/10 border-amber-500/25' : canSwitchWithoutSave ? 'bg-sky-500/10 border-sky-500/25' : 'bg-rose-500/10 border-rose-500/25'}">
        <div class="flex items-start gap-2.5">
          <svg class="w-4 h-4 mt-0.5 shrink-0 {canSaveCurrent ? 'text-amber-400' : canSwitchWithoutSave ? 'text-sky-400' : 'text-rose-400'}" fill="none" stroke="currentColor" viewBox="0 0 24 24" stroke-width="2">
            <path stroke-linecap="round" stroke-linejoin="round" d="M12 9v3.75m-9.303 3.376c-.866 1.5.217 3.374 1.948 3.374h14.71c1.73 0 2.813-1.874 1.948-3.374L13.949 3.378c-.866-1.5-3.032-1.5-3.898 0L2.697 16.126zM12 15.75h.007v.008H12v-.008z" />
          </svg>
          <div class="text-[13px] leading-relaxed {canSaveCurrent ? 'text-amber-200' : canSwitchWithoutSave ? 'text-sky-200' : 'text-rose-200'}">
            {#if isTeamUnfinished}
              <strong>{t("Pertandingan beregu belum selesai")}</strong> {t("(skor tim")} <span class="font-bold text-white">{currentSummary?.teamScoreText || "0 – 0"}</span>{t("). Tekan")} <strong>{t("Selesaikan beregu")}</strong> {t("dulu di panel skor.")}
            {:else if canSaveCurrent}
              <strong>{t("Partai saat ini belum disimpan")}</strong> {t("({akaName} vs {aoName} · skor", { akaName: currentSummary?.akaName, aoName: currentSummary?.aoName })} <span class="font-bold text-white">{currentSummary?.scoreText}</span>{t(", pemenang")} <strong class="text-white">{currentSummary?.detectedWinnerSide === "1" ? "AKA" : currentSummary?.detectedWinnerSide === "2" ? "AO" : t("SERI")}</strong>{t("). Hasilnya ikut tersimpan saat kamu lanjut.")}
            {:else if canSwitchWithoutSave}
              <strong>{t("Partai saat ini belum dimulai")}</strong> {t("({akaName} vs {aoName} · skor masih", { akaName: currentSummary?.akaName, aoName: currentSummary?.aoName })} <span class="font-bold text-white">0 – 0</span>{t("). Kamu bisa langsung pindah ke partai lain.")}
            {:else}
              <strong>{t("Partai saat ini belum selesai")}</strong> {t("({akaName} vs {aoName} · belum ada pemenang). Pilih dulu pemenangnya di panel skor.", { akaName: currentSummary?.akaName, aoName: currentSummary?.aoName })}
            {/if}
          </div>
        </div>
      </div>
    {/if}

    {#if isLoading}
      <div class="py-16 flex flex-col items-center justify-center gap-2.5 text-zinc-400 text-[13px] leading-4">
        <div class="w-6 h-6 border-2 border-white/70 border-t-transparent rounded-full animate-spin"></div>
        <span>{t("Membuka daftar partai…")}</span>
      </div>
    {:else if loadError}
      <div class="p-6 text-center text-[13px] leading-4 text-rose-400">{loadError}</div>
    {:else}
      <!-- Prominent Next Match Player Preview -->
      <div class="px-5 py-4 bg-[#111215] border-b border-white/[0.08] shrink-0">
        {#if selected}
          {@const sel = selected}
          {@const akaLogo = sel.match.atlet1_logo ? logoMap[sel.match.atlet1_logo] || (sel.match.atlet1_logo.startsWith("/img/") ? sel.match.atlet1_logo : null) : null}
          {@const aoLogo = sel.match.atlet2_logo ? logoMap[sel.match.atlet2_logo] || (sel.match.atlet2_logo.startsWith("/img/") ? sel.match.atlet2_logo : null) : null}
          <div class="space-y-2.5">
            <div class="flex items-center justify-between gap-2 text-[13px] leading-4">
              <div class="flex items-center gap-2 min-w-0">
                <span class="px-1.5 py-0.5 rounded bg-white/[0.08] text-white font-bold text-[13px] leading-4 shrink-0">
                  {sel.fromOtherBagan ? t("Bagan lain") : t("Berikutnya")}
                </span>
                <span class="text-zinc-300 font-bold truncate uppercase">{sel.baganName}</span>
              </div>
              <span class="text-zinc-400 shrink-0 font-bold">
                {t("Partai {no} · {round}", { no: sel.match.urutan || 1, round: formatRoundLabel(sel.match, sel.baganInfo, sel.baganName, sel.allInBagan) })}
              </span>
            </div>

            <div class="grid grid-cols-1 sm:grid-cols-[1fr_auto_1fr] items-stretch gap-2.5">
              <!-- AKA Player Card -->
              <div class="rounded-xl border p-3 bg-red-950/30 border-red-500/35 flex items-center gap-2.5 min-w-0">
                {#if akaLogo}
                  <div class="w-10 h-10 rounded-lg bg-white p-1 flex items-center justify-center shrink-0">
                    <img src={akaLogo} alt="" class="w-full h-full object-contain" />
                  </div>
                {:else}
                  <div class="w-10 h-10 rounded-lg bg-red-600/20 border border-red-500/40 flex items-center justify-center text-[13px] leading-4 font-black text-red-300 shrink-0">
                    AKA
                  </div>
                {/if}
                <div class="min-w-0 flex-1">
                  <div class="flex items-center gap-1.5">
                    <span class="text-[13px] leading-4 font-black text-red-400">AKA</span>
                    {#if sel.match._projectedSide === "1"}
                      <span class="px-1.5 py-0.5 rounded bg-amber-500/20 border border-amber-500/40 text-amber-300 text-[13px] leading-4 font-bold">
                        {t("Pemenang partai ini")}
                      </span>
                    {/if}
                  </div>
                  <div class="text-sm font-black text-white truncate uppercase leading-tight mt-0.5">
                    {sel.match.atlet1_nama || "AKA"}
                  </div>
                  <div class="text-[13px] leading-4 text-zinc-400 truncate">
                    {sel.match.atlet1_kontingen || "-"}
                  </div>
                </div>
              </div>

              <!-- VS Divider -->
              <div class="flex items-center justify-center">
                <span class="px-2 py-1 rounded-lg bg-white/[0.05] border border-white/[0.08] text-[13px] leading-4 font-black text-zinc-400">
                  VS
                </span>
              </div>

              <!-- AO Player Card -->
              <div class="rounded-xl border p-3 bg-blue-950/30 border-blue-500/35 flex items-center gap-2.5 min-w-0">
                {#if aoLogo}
                  <div class="w-10 h-10 rounded-lg bg-white p-1 flex items-center justify-center shrink-0">
                    <img src={aoLogo} alt="" class="w-full h-full object-contain" />
                  </div>
                {:else}
                  <div class="w-10 h-10 rounded-lg bg-blue-600/20 border border-blue-500/40 flex items-center justify-center text-[13px] leading-4 font-black text-blue-300 shrink-0">
                    AO
                  </div>
                {/if}
                <div class="min-w-0 flex-1">
                  <div class="flex items-center gap-1.5">
                    <span class="text-[13px] leading-4 font-black text-blue-400">AO</span>
                    {#if sel.match._projectedSide === "2"}
                      <span class="px-1.5 py-0.5 rounded bg-amber-500/20 border border-amber-500/40 text-amber-300 text-[13px] leading-4 font-bold">
                        {t("Pemenang partai ini")}
                      </span>
                    {/if}
                  </div>
                  <div class="text-sm font-black text-white truncate uppercase leading-tight mt-0.5">
                    {sel.match.atlet2_nama || "AO"}
                  </div>
                  <div class="text-[13px] leading-4 text-zinc-400 truncate">
                    {sel.match.atlet2_kontingen || "-"}
                  </div>
                </div>
              </div>
            </div>
          </div>
        {:else}
          <div class="rounded-xl border border-white/[0.08] bg-[#181a20] p-3.5 flex items-center justify-between gap-3">
            <span class="text-[13px] leading-4 text-zinc-300">
              {t("Partai di bagan ini sudah habis. Pilih dari bagan lain.")}
            </span>
            {#if allBagans.length > 1 && activeTab !== "other"}
              <button
                type="button"
                onclick={() => (activeTab = "other")}
                class="h-10 px-3 bg-white/[0.06] hover:bg-white/[0.12] text-white text-[13px] leading-4 font-semibold rounded-lg border border-white/[0.1] shrink-0 cursor-pointer"
              >
                {t("Bagan lain")}
              </button>
            {/if}
          </div>
        {/if}
      </div>

      <!-- Tabs to pick a different match if desired -->
      <div class="px-5 pt-3 pb-2 border-b border-white/[0.08] flex items-center justify-between gap-2 shrink-0">
        <div class="flex items-center gap-1 p-0.5 rounded-xl bg-[#111215] border border-white/[0.08]">
          <button
            type="button"
            onclick={() => (activeTab = "current")}
            class="px-3 h-10 rounded-lg text-[13px] leading-4 font-bold transition cursor-pointer {activeTab === 'current'
              ? 'bg-white text-black'
              : 'text-zinc-400 hover:text-white'}"
          >
            {t("Bagan ini ({n})", { n: unplayedCurrentMatches.length })}
          </button>
          {#if allBagans.length > 1}
            <button
              type="button"
              onclick={() => (activeTab = "other")}
              class="px-3 h-10 rounded-lg text-[13px] leading-4 font-bold transition cursor-pointer {activeTab === 'other'
                ? 'bg-white text-black'
                : 'text-zinc-400 hover:text-white'}"
            >
              {t("Bagan lain ({n})", { n: allBagans.length - 1 })}
            </button>
          {/if}
        </div>

        {#if activeTab === "current"}
          <label class="inline-flex items-center gap-2 h-10 text-[13px] leading-4 text-zinc-300 cursor-pointer">
            <input type="checkbox" bind:checked={showFinishedInCurrent} class="w-4 h-4 accent-white cursor-pointer" />
            <span>{t("Tampilkan yang selesai")}</span>
          </label>
        {:else}
          <label class="inline-flex items-center gap-2 h-10 text-[13px] leading-4 text-zinc-300 cursor-pointer">
            <input type="checkbox" bind:checked={showFinishedInOther} class="w-4 h-4 accent-white cursor-pointer" />
            <span>{t("Tampilkan yang selesai")}</span>
          </label>
        {/if}
      </div>

      <!-- Match List (click to preview) -->
      <div class="flex-1 overflow-y-auto min-h-0 p-4 space-y-2">
        {#if activeTab === "current"}
          {#if displayedCurrentMatches.length === 0}
            <div class="py-8 text-center text-[13px] leading-4 text-zinc-400">
              {t("Semua partai di bagan ini sudah selesai.")}
            </div>
          {:else}
            {#each displayedCurrentMatches as m (m.id)}
              {@const isCurrent = m.id === currentMatchId}
              {@const isPicked = selected?.match.id === m.id && selected?.baganId === currentBaganId}
              <button
                type="button"
                disabled={isCurrent || isSubmitting}
                onclick={() =>
                  selectCandidate({
                    match: m,
                    baganId: currentBaganId,
                    baganName: currentBaganName || currentBaganInfo?.nama_bagan || t("Bagan #{id}", { id: currentBaganId }),
                    baganInfo: currentBaganInfo,
                    allInBagan: currentMatches,
                    fromOtherBagan: false,
                  })}
                class="w-full text-left px-3.5 py-2.5 rounded-xl border transition flex items-center justify-between gap-3 {isCurrent
                  ? 'bg-white/[0.03] border-white/15 opacity-50 cursor-default'
                  : isPicked
                  ? 'bg-white/[0.08] border-white/50 ring-1 ring-white/25 cursor-pointer'
                  : 'bg-[#111215] border-white/[0.08] hover:border-white/25 hover:bg-white/[0.04] cursor-pointer'}"
              >
                <div class="min-w-0 flex-1 space-y-1">
                  <div class="flex items-center flex-wrap gap-1.5 text-[13px] leading-4">
                    <span class="font-bold text-zinc-200">{t("Partai {no}", { no: m.urutan || 1 })}</span>
                    <span class="text-zinc-400">·</span>
                    <span class="text-zinc-400 uppercase">
                      {formatRoundLabel(m, currentBaganInfo, currentBaganName, currentMatches)}
                    </span>
                    {#if isCurrent}
                      <span class="px-1.5 py-0.5 rounded bg-amber-500/20 text-amber-300 font-bold">{t("Sedang dibuka")}</span>
                    {:else if m._projectedSide}
                      <span class="px-1.5 py-0.5 rounded bg-amber-500/15 text-amber-300 font-bold">{t("Menunggu partai ini")}</span>
                    {:else if m.selesai}
                      <span class="px-1.5 py-0.5 rounded bg-emerald-500/15 text-emerald-300 font-bold">{t("Selesai")}</span>
                    {/if}
                  </div>
                  <div class="grid grid-cols-1 sm:grid-cols-2 gap-1 text-[13px] leading-4">
                    <div class="flex items-center gap-1.5 min-w-0">
                      <span class="w-1.5 h-1.5 rounded-full bg-red-500 shrink-0"></span>
                      <span class="font-bold text-white truncate">{m.atlet1_nama || "AKA"}</span>
                      {#if m.atlet1_kontingen}
                        <span class="text-[13px] leading-4 text-zinc-400 truncate">({m.atlet1_kontingen})</span>
                      {/if}
                    </div>
                    <div class="flex items-center gap-1.5 min-w-0">
                      <span class="w-1.5 h-1.5 rounded-full bg-blue-500 shrink-0"></span>
                      <span class="font-bold text-white truncate">{m.atlet2_nama || "AO"}</span>
                      {#if m.atlet2_kontingen}
                        <span class="text-[13px] leading-4 text-zinc-400 truncate">({m.atlet2_kontingen})</span>
                      {/if}
                    </div>
                  </div>
                </div>
                {#if isPicked}
                  <span class="text-[13px] leading-4 font-bold px-2 py-0.5 rounded bg-white text-black shrink-0">{t("Dipilih")}</span>
                {/if}
              </button>
            {/each}
          {/if}
        {:else}
          <!-- Bagan Lain Tab -->
          <div class="space-y-2 pb-2">
            <input
              type="text"
              bind:value={searchQuery}
              placeholder={t("Cari nomor tanding atau kode bagan")}
              class="w-full bg-[#111215] text-[13px] leading-4 text-white px-3 py-2 rounded-xl border border-white/[0.1] focus:border-white outline-none select-text"
            />
            {#if hasScheduleFilter}
              <div class="flex flex-wrap items-center gap-2">
                {#if dayOptions.length > 0}
                  <div class="flex items-center flex-wrap gap-1 p-0.5 rounded-xl bg-[#111215] border border-white/[0.08]">
                    <button
                      type="button"
                      onclick={() => (otherDayId = "all")}
                      class="px-2.5 h-10 rounded-lg text-[13px] leading-4 font-bold transition cursor-pointer {otherDayId === 'all'
                        ? 'bg-white text-black'
                        : 'text-zinc-400 hover:text-white'}"
                    >
                      {t("Semua hari")}
                    </button>
                    {#each dayOptions as d (d.dayId)}
                      <button
                        type="button"
                        onclick={() => (otherDayId = d.dayId)}
                        title={d.date ? `${d.label} (${d.date}${d.isToday ? ` ${t("· Hari ini")}` : ''})` : d.label}
                        class="px-2.5 h-10 rounded-lg text-[13px] leading-4 font-bold transition cursor-pointer inline-flex items-center gap-1 {otherDayId === d.dayId
                          ? 'bg-white text-black'
                          : 'text-zinc-400 hover:text-white'}"
                      >
                        <span>{d.label}</span>
                        {#if d.isToday}
                          <span class="w-1.5 h-1.5 rounded-full {otherDayId === d.dayId ? 'bg-emerald-600' : 'bg-emerald-400'}"></span>
                        {/if}
                      </button>
                    {/each}
                  </div>
                {/if}

                {#if tatamiOptions.length > 0}
                  <div class="flex items-center flex-wrap gap-1 p-0.5 rounded-xl bg-[#111215] border border-white/[0.08]">
                    <button
                      type="button"
                      onclick={() => (otherTatami = "all")}
                      class="px-2.5 h-10 rounded-lg text-[13px] leading-4 font-bold transition cursor-pointer {otherTatami === 'all'
                        ? 'bg-white text-black'
                        : 'text-zinc-400 hover:text-white'}"
                    >
                      {t("Semua tatami")}
                    </button>
                    {#each tatamiOptions as t (t.tatamiNumber)}
                      <button
                        type="button"
                        onclick={() => (otherTatami = t.tatamiNumber)}
                        class="px-2.5 h-10 rounded-lg text-[13px] leading-4 font-bold transition cursor-pointer {otherTatami === t.tatamiNumber
                          ? 'bg-white text-black'
                          : 'text-zinc-400 hover:text-white'}"
                      >
                        {t.label}
                      </button>
                    {/each}
                  </div>
                {/if}
              </div>
            {/if}
          </div>

          {#if filteredOtherBagans.length === 0}
            <div class="py-8 text-center text-[13px] leading-4 text-zinc-400 space-y-2">
              <div>{t("Tidak ada bagan lain yang cocok.")}</div>
              {#if otherDayId !== "all" || otherTatami !== "all"}
                <button
                  type="button"
                  onclick={() => {
                    otherDayId = "all";
                    otherTatami = "all";
                  }}
                  class="px-3 h-10 rounded-lg text-[13px] leading-4 font-semibold text-zinc-200 bg-white/[0.06] hover:bg-white/[0.12] border border-white/[0.1] transition cursor-pointer"
                >
                  {t("Tampilkan semua bagan")}
                </button>
              {/if}
            </div>
          {:else}
            {#each filteredOtherBagans as b (b.id)}
              {@const locked = isBaganLocked(b)}
              {@const expanded = expandedBaganId === b.id}
              {@const rawRows = baganMatchesCache[b.id] || []}
              {@const projectedRows = applyProjection(b.id, rawRows)}
              {@const playable = projectedRows.filter((m) => isPlayableBout(m, projectedRows))}
              {@const visibleRows = showFinishedInOther ? playable : playable.filter((m) => !m.selesai)}
              <div class="rounded-xl border border-white/[0.08] bg-[#111215] overflow-hidden">
                <button
                  type="button"
                  disabled={locked}
                  onclick={() => toggleExpandBagan(b)}
                  class="w-full text-left px-3.5 py-2.5 flex items-center justify-between gap-2 transition {locked
                    ? 'opacity-45 cursor-not-allowed'
                    : 'hover:bg-white/[0.03] cursor-pointer'}"
                >
                  <div class="min-w-0 flex items-center gap-2">
                    {#if b.kode}
                      <span class="px-1.5 py-0.5 rounded text-[13px] leading-4 font-bold bg-white/[0.06] text-zinc-300 border border-white/[0.08] shrink-0">
                        {b.kode}
                      </span>
                    {/if}
                    <span class="text-[13px] leading-4 font-bold text-white truncate">
                      {b.nama_bagan || t("Bagan #{id}", { id: b.id })}
                    </span>
                  </div>
                  <div class="flex items-center gap-2 shrink-0 text-[13px] leading-4 text-zinc-400">
                    {#if locked}
                      <span class="text-amber-400">{t("Terkunci")}</span>
                    {:else}
                      {#if isBaganCompleted(b)}
                        <span class="px-1.5 py-0.5 rounded text-[13px] leading-4 font-bold bg-emerald-500/15 text-emerald-300 border border-emerald-500/30">{t("Selesai")}</span>
                      {/if}
                      <svg class="w-4 h-4 {expanded ? 'rotate-180' : ''}" fill="none" stroke="currentColor" viewBox="0 0 24 24" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2.2" d="M19 9l-7 7-7-7" /></svg>
                    {/if}
                  </div>
                </button>

                {#if expanded}
                  <div class="border-t border-white/[0.06] p-2 space-y-1.5 bg-[#0d0f12]">
                    {#if loadingBaganId === b.id}
                      <div class="py-3 text-center text-[13px] leading-4 text-zinc-400">{t("Membuka partai…")}</div>
                    {:else if visibleRows.length === 0}
                      <div class="py-3 text-center text-[13px] leading-4 text-zinc-400">
                        {playable.length === 0 ? t("Belum ada partai siap main.") : t("Semua partai di bagan ini sudah selesai.")}
                      </div>
                    {:else}
                      {#each visibleRows as m (m.id)}
                        {@const isPicked = selected?.match.id === m.id && selected?.baganId === b.id}
                        <button
                          type="button"
                          disabled={isSubmitting}
                          onclick={() =>
                            selectCandidate({
                              match: m,
                              baganId: b.id,
                              baganName: b.nama_bagan || t("Bagan #{id}", { id: b.id }),
                              baganInfo: b,
                              allInBagan: projectedRows,
                              fromOtherBagan: true,
                            })}
                          class="w-full text-left px-3 h-10 rounded-lg border transition flex items-center justify-between gap-2 cursor-pointer {isPicked
                            ? 'bg-white/[0.08] border-white/50'
                            : 'border-white/[0.07] bg-[#181a20] hover:border-white/25 hover:bg-white/[0.05]'}"
                        >
                          <div class="min-w-0 flex-1">
                            <div class="flex items-center flex-wrap gap-1.5 text-[13px] leading-4 text-zinc-400">
                              <span class="font-bold text-zinc-200">{t("Partai {no}", { no: m.urutan || 1 })}</span>
                              <span>·</span>
                              <span class="uppercase">{formatRoundLabel(m, b, b.nama_bagan || "", projectedRows)}</span>
                              {#if m._projectedSide}
                                <span class="px-1 rounded bg-amber-500/15 text-amber-300 font-bold">{t("Perkiraan")}</span>
                              {:else if m.selesai}
                                <span class="px-1 rounded bg-emerald-500/15 text-emerald-300 font-bold">{t("Selesai")}</span>
                              {/if}
                            </div>
                            <div class="text-[13px] leading-4 font-bold truncate mt-0.5">
                              <span class="text-red-400">{m.atlet1_nama || "AKA"}</span>
                              <span class="text-zinc-400 mx-1.5 text-[13px] leading-4">{t("vs")}</span>
                              <span class="text-blue-400">{m.atlet2_nama || "AO"}</span>
                            </div>
                          </div>
                          {#if isPicked}
                            <span class="text-[13px] leading-4 font-bold px-2 py-0.5 rounded bg-white text-black shrink-0">{t("Dipilih")}</span>
                          {/if}
                        </button>
                      {/each}
                    {/if}
                  </div>
                {/if}
              </div>
            {/each}
          {/if}
        {/if}
      </div>
    {/if}

    <!-- Footer: Batal & Simpan & Load Next Match (or Pindah Tanpa Simpan on untouched 0-0 bouts) -->
    <div class="px-5 py-3.5 bg-[#111215] border-t border-white/[0.08] flex items-center justify-end gap-2 shrink-0">
      <button
        type="button"
        onclick={onClose}
        disabled={isSubmitting}
        class="h-10 px-4 bg-white/[0.04] hover:bg-white/[0.08] text-zinc-200 border border-white/[0.1] font-semibold text-[13px] leading-4 rounded-xl transition cursor-pointer disabled:opacity-40"
      >
        {t("Batal")}
      </button>
      {#if canSwitchWithoutSave}
        <button
          type="button"
          onclick={handleSwitchWithoutSaveClick}
          disabled={!canConfirmWithoutSave}
          title={!selected ? t("Pilih dulu partainya") : t("Pindah ke partai yang dipilih. Partai kosong ini tidak disimpan")}
          class="h-10 px-4 bg-white hover:bg-zinc-200 text-black font-bold text-[13px] leading-4 rounded-xl shadow-md transition active:scale-[0.98] disabled:opacity-40 disabled:cursor-not-allowed flex items-center gap-1.5 cursor-pointer"
        >
          <span>{isSubmitting ? t("Membuka…") : t("Pindah ke partai ini")}</span>
          <svg class="w-3.5 h-3.5" fill="none" stroke="currentColor" viewBox="0 0 24 24" stroke-width="2.4">
            <path stroke-linecap="round" stroke-linejoin="round" d="M13 7l5 5m0 0l-5 5m5-5H6" />
          </svg>
        </button>
      {:else}
        <button
          type="button"
          onclick={handleConfirmClick}
          disabled={!canConfirm}
          title={!canSaveCurrent
            ? isTeamUnfinished
              ? t("Selesaikan dulu pertandingan beregunya")
              : t("Pilih dulu pemenang partai yang sedang dibuka")
            : !selected
            ? t("Pilih dulu partainya")
            : ""}
          class="h-10 px-4 font-bold text-[13px] leading-4 rounded-xl shadow-md transition active:scale-[0.98] disabled:opacity-40 disabled:cursor-not-allowed flex items-center gap-1.5 cursor-pointer {isCurrentSavedFinished
            ? 'bg-white hover:bg-zinc-200 text-black'
            : 'bg-emerald-600 hover:bg-emerald-500 text-white'}"
        >
          {#if isSubmitting}
            <span>{isCurrentSavedFinished ? t("Membuka…") : t("Menyimpan…")}</span>
          {:else}
            <span>{isCurrentSavedFinished ? t("Buka partai ini") : t("Simpan dan lanjut")}</span>
            <svg class="w-3.5 h-3.5" fill="none" stroke="currentColor" viewBox="0 0 24 24" stroke-width="2.4">
              <path stroke-linecap="round" stroke-linejoin="round" d="M13 7l5 5m0 0l-5 5m5-5H6" />
            </svg>
          {/if}
        </button>
      {/if}
    </div>
  </div>
</div>
