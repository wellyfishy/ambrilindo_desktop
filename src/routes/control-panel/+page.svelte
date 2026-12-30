<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import { onMount } from "svelte";
  import { page } from "$app/state";
  import { invoke, setConnectionConfig, getHostBaseUrl, isClientMode, isHostReachable } from "$lib/api_client";
  import { emit } from "@tauri-apps/api/event";
  import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
  import type { DetailBaganItem, BaganItem, SaveMatchInput, TeamMatchInfo, AssignBoutAthletesInput } from "$lib/types";
  import ControlPanelView from "$lib/components/ControlPanelView.svelte";
  import { clearLiveDraft } from "$lib/liveDraft";
  import { ask, tell } from "$lib/ask.svelte";
  import { reason } from "$lib/eventData.svelte";

  let overrideMatchId = $state<number | null>(null);
  let overrideBaganId = $state<number | null>(null);
  let matchId = $derived(overrideMatchId ?? Number(page.url.searchParams.get("matchId") || "0"));
  let baganId = $derived(overrideBaganId ?? Number(page.url.searchParams.get("baganId") || "0"));

  let currentMatch = $state<DetailBaganItem | null>(null);
  let allMatchesInBagan = $state<DetailBaganItem[]>([]);
  let teamMatchInfo = $state<TeamMatchInfo | null>(null);
  let baganInfo = $state<BaganItem | null>(null);
  let baganName = $state<string>("");
  let eventName = $state<string>("AMBRILINDO KARATE CHAMPIONSHIP"); // placeholder: the scoreboard hides it
  let tatamiNumber = $state<number>(1);
  let logoMap = $state<Record<string, string>>({});
  let isLoading = $state<boolean>(true);
  let errorMessage = $state<string | null>(null);
  /** Opened for a tatami (QR / venue portal) while no match runs there yet */
  let standbyTatami = $state<number | null>(null);

  let isFestival = $derived(
    (matchId === 0 && baganId === 0) ||
    page.url.searchParams.get("isFestival") === "true" ||
    String(baganInfo?.kode || "").toUpperCase().startsWith("F") ||
    (baganName || baganInfo?.nama_bagan || "").toUpperCase().includes("FESTIVAL")
  );


  function applyAssignedTatami(m: DetailBaganItem | null | undefined, hasExplicitTatami: boolean) {
    const assigned = m?.assigned_tatami_id;
    if (!hasExplicitTatami && assigned && assigned > 0) {
      tatamiNumber = assigned;
    }
  }

  /** followActiveBout: after a team bout is saved, open the next bout to play */
  async function loadMatchData(
    opts: { followActiveBout?: boolean; silent?: boolean; keepTatami?: boolean } = {}
  ) {
    const showSpinner = !opts.silent || !currentMatch;
    if (showSpinner) {
      isLoading = true;
      errorMessage = null;
    }

    const qHost = page.url.searchParams.get("hostUrl") || page.url.searchParams.get("host");
    if (qHost) {
      setConnectionConfig("client", qHost);
    }

    const rawParamTatami = page.url.searchParams.get("tatami");
    const parsedTatami = parseInt(rawParamTatami || "1", 10);
    const hasExplicitTatami = opts.keepTatami || (!!rawParamTatami && !isNaN(parsedTatami) && parsedTatami > 0);
    if (!opts.keepTatami) {
      tatamiNumber = hasExplicitTatami ? parsedTatami : 1;
    }

    // Opened for a tatami only (operator QR code / venue portal): follow the match the host
    // runs there. Never start a stand-in match: it would take the tatami over from the real
    // control panel and show "AKA CONTESTANT" on the scoreboard and tablets.
    const sp = page.url.searchParams;
    const explicitFestival =
      sp.get("isFestival") === "true" || sp.has("aka") || sp.has("ao") || sp.has("cat");
    if (matchId === 0 && baganId === 0 && !explicitFestival) {
      const ev = sp.get("event");
      try {
        const res = await fetch(
          `${getHostBaseUrl()}/api/tatami/${tatamiNumber}/current-match${ev ? `?event=${ev}` : ""}`
        );
        if (!res.ok) throw new Error(t("HTTP {status}", { status: res.status }));
        const m = (await res.json())?.data;
        if (m?.id && m?.bagan_id) {
          const u = new URL(window.location.href);
          u.searchParams.set("matchId", String(m.id));
          u.searchParams.set("baganId", String(m.bagan_id));
          window.location.replace(u.toString());
          return;
        }
        standbyTatami = tatamiNumber;
        errorMessage = t("Belum ada partai yang dibuka. Buka dulu dari Bagan atau Jadwal di laptop utama.");
      } catch (err: any) {
        console.warn("Laptop utama tidak terjangkau:", err);
        standbyTatami = tatamiNumber;
        errorMessage = t("Belum tersambung ke laptop utama. Cek Wi-Fi, lalu muat ulang.");
      }
      isLoading = false;
      return;
    }

    // Handle stateless Festival match (no database required when matchId and baganId are 0)
    if (matchId === 0 && baganId === 0) {
      const qAka = page.url.searchParams.get("aka") || t("Atlet AKA");
      const qAkaClub = page.url.searchParams.get("aka_club") || "None";
      const qAo = page.url.searchParams.get("ao") || t("Atlet AO");
      const qAoClub = page.url.searchParams.get("ao_club") || "None";
      const qCat = page.url.searchParams.get("cat") || "FESTIVAL";
      const qDisc = (page.url.searchParams.get("disc") || "kumite").toLowerCase();

      currentMatch = {
        id: 0,
        bagan_id: 0,
        round: 1,
        urutan: 1,
        atlet1_id: null,
        atlet2_id: null,
        score1: "0",
        score2: "0",
        scorekecil1: null,
        scorekecil2: null,
        // Card held from the start when ?vr=1 (true = card still held)
        vr1: page.url.searchParams.get("vr") === "1",
        vr2: page.url.searchParams.get("vr") === "1",
        kata1: null,
        kata2: null,
        pemenang: null,
        hantei: false,
        selesai: false,
        team: false,
        assigned_tatami_id: tatamiNumber,
        kode: "000",
        atlet1_nama: qAka,
        atlet1_kontingen: qAkaClub,
        atlet2_nama: qAo,
        atlet2_kontingen: qAoClub,
      };
      baganName = qCat;
      baganInfo = {
        id: 0,
        event_id: null,
        nama_bagan: qCat,
        nomor_tanding_id: null,
        tipe_tanding: qDisc === "kata" ? "1" : "2",
        juara_1_id: null,
        juara_2_id: null,
        juara_3a_id: null,
        juara_3b_id: null,
        peringkat_5_id: null,
        peringkat_6_id: null,
        peringkat_7_id: null,
        peringkat_8_id: null,
        round_robin: false,
        pool: 1,
        kode: "000",
        is_bob: false,
        // Ad hoc match: Video Review on with ?vr=1
        has_vr: page.url.searchParams.get("vr") === "1",
      };
      isLoading = false;
      return;
    }

    try {
      if (!matchId || !baganId) {
        throw new Error(t("Partainya tidak dikenali. Buka lagi dari Bagan atau Jadwal."));
      }

      // 1. Team match info first (Kumite Beregu): the host creates missing bouts and gives
      //    untouched bouts their VR card back here, so the bout list read next is current.
      //    (Reading the bouts first showed both cards "hangus" on a team match's first open.)
      let teamInfoResult: TeamMatchInfo | null = null;
      let teamInfoError: unknown = null;
      try {
        teamInfoResult = await invoke("get_team_match_info", { matchId });
      } catch (e) {
        teamInfoError = e;
      }

      // 2. Fetch all matches in this bagan
      const matches: DetailBaganItem[] = await invoke("get_detail_bagan", { baganId });
      let nextTeamInfo: TeamMatchInfo | null = null;
      let nextMatch: DetailBaganItem | null = null;

      try {
        if (teamInfoError) throw teamInfoError;
        const tInfo = teamInfoResult as TeamMatchInfo;
        if (tInfo && tInfo.is_team_match) {
          nextTeamInfo = tInfo;
          // Determine target match: active bout or currently focused bout.
          // When all bouts are already finished after saving the final bout, stay on the bout
          // just saved instead of snapping back to Partai 1 (keeps the Team Result Banner clean).
          const hasUnplayed = tInfo.bouts.some((b) => !b.selesai);
          let targetBoutId = tInfo.active_bout_id;
          if (
            currentMatch &&
            tInfo.bouts.some((b) => b.bout_id === currentMatch?.id) &&
            (!opts.followActiveBout || !hasUnplayed)
          ) {
            targetBoutId = currentMatch.id;
          }
          let foundBout = matches.find((m) => m.id === targetBoutId);
          if (!foundBout && targetBoutId > 0) {
            try {
              foundBout = (await invoke<DetailBaganItem | null>("get_detail_bagan_by_id", { matchId: targetBoutId })) ?? undefined;
            } catch (_) {}
          }
          if (foundBout) {
            nextMatch = foundBout;
          } else {
            const foundParent = matches.find((m) => m.id === matchId);
            if (foundParent) {
              nextMatch = foundParent;
            }
          }
        } else {
          nextTeamInfo = null;
          const found = matches.find((m) => m.id === matchId);
          if (!found) {
            throw new Error(t("Partai ini sudah tidak ada di bagannya. Buka lagi dari Bagan."));
          }
          nextMatch = found;
        }
      } catch (e) {
        console.warn("get_team_match_info check:", e);
        nextTeamInfo = null;
        const found = matches.find((m) => m.id === matchId);
        if (!found) {
          throw new Error(t("Partai ini sudah tidak ada di bagannya. Buka lagi dari Bagan."));
        }
        nextMatch = found;
      }

      // 3. Fetch bagan info directly by baganId
      let nextBaganInfo: BaganItem | null = baganInfo;
      let nextBaganName: string = baganName;
      try {
        const b: BaganItem | null = await invoke("get_bagan_by_id", { baganId });
        if (b) {
          nextBaganInfo = b;
          nextBaganName = b.nama_bagan || "";
        }
      } catch (e) {
        console.warn("Gagal memuat info bagan by ID:", e);
      }

      // 3b. The event's real name for the scoreboard header (otherwise every scoreboard
      //     shows this page's placeholder title instead of the championship's name)
      let nextEventName = eventName;
      if (nextBaganInfo?.event_id) {
        try {
          const events: { id: number; nama_event: string | null }[] = await invoke("get_events");
          const ev = events.find((e) => e.id === nextBaganInfo?.event_id);
          if (ev?.nama_event) nextEventName = ev.nama_event;
        } catch (e) {
          console.warn("Gagal memuat nama event:", e);
        }
      }

      // 4. Resolve logos if present
      const map: Record<string, string> = {};
      const logoCandidates = [
        nextMatch?.atlet1_logo,
        nextMatch?.atlet2_logo,
        nextTeamInfo?.team_aka_logo,
        nextTeamInfo?.team_ao_logo,
      ];
      for (const logoKey of logoCandidates) {
        if (logoKey && !map[logoKey]) {
          if (logoKey.startsWith("/img/") || logoKey.startsWith("http://") || logoKey.startsWith("https://") || logoKey.startsWith("data:")) {
            map[logoKey] = logoKey;
            continue;
          }
          try {
            const dataUrl: string | null = await invoke("get_media_data_url", {
              relativePath: logoKey,
            });
            if (dataUrl) map[logoKey] = dataUrl;
          } catch (e) {
            console.warn("Gagal memuat logo:", logoKey, e);
          }
        }
      }

      // Commit all state atomically so ControlPanelView receives the new discipline,
      // bagan metadata, logos, and match in a single reactive flush (no stale Kata/Kumite flash).
      allMatchesInBagan = matches;
      teamMatchInfo = nextTeamInfo;
      baganInfo = nextBaganInfo;
      baganName = nextBaganName;
      eventName = nextEventName;
      logoMap = map;
      if (nextMatch) {
        applyAssignedTatami(nextMatch, hasExplicitTatami);
        currentMatch = nextMatch;
      }
    } catch (err: any) {
      console.error("Gagal memuat detail partai:", err);
      if (showSpinner) {
        // Never show a stand-in match: scoring it would write results nowhere.
        errorMessage = t("Partai ini tidak bisa dibuka. Cek sambungan ke laptop utama.");
      } else {
        void tell(t("Data partai belum diperbarui"), reason(err));
      }
    } finally {
      if (showSpinner) isLoading = false;
    }
  }

  async function handleCloseWindow() {
    // Opened from the venue portal in a browser: there is no window to close, go back
    if (typeof window !== "undefined" && !(window as any).__TAURI_INTERNALS__) {
      window.location.href = "/";
      return;
    }
    try {
      await invoke("close_control_panel_window", { matchId });
    } catch (_) {}
    try {
      const appWindow = getCurrentWebviewWindow();
      await appWindow.close();
    } catch (e) {
      console.warn("Tauri getCurrentWebviewWindow failed, fallback window.close():", e);
      window.close();
    }
  }

  async function handleSwitchBout(boutId: number) {
    let target = allMatchesInBagan.find((m) => m.id === boutId);
    if (!target) {
      try {
        target = (await invoke<DetailBaganItem | null>("get_detail_bagan_by_id", { matchId: boutId })) ?? undefined;
      } catch (_) {}
    }
    if (!target) {
      try {
        const matches: DetailBaganItem[] = await invoke("get_detail_bagan", { baganId });
        allMatchesInBagan = matches;
        target = matches.find((m) => m.id === boutId);
      } catch (_) {}
    }
    if (target) {
      currentMatch = target;
    }

    if (teamMatchInfo) {
      try {
        const tInfo: TeamMatchInfo = await invoke("get_team_match_info", {
          matchId: teamMatchInfo.parent_match_id,
        });
        teamMatchInfo = tInfo;
      } catch (_) {}
    }
  }

  async function handleAddBout() {
    if (!teamMatchInfo) return;
    try {
      const created = await invoke<{ bout_id: number }>("add_team_bout", { parentMatchId: teamMatchInfo.parent_match_id });
      await loadMatchData({ followActiveBout: true, silent: true });
      if (created?.bout_id) {
        await handleSwitchBout(created.bout_id);
      }
    } catch (err: any) {
      await tell(t("Partai belum bisa ditambah"), reason(err));
    }
  }

  async function handleDeleteBout(boutId: number) {
    const bout = teamMatchInfo?.bouts.find((b) => b.bout_id === boutId);
    const yes = await ask({ title: bout ? t("Hapus partai {no}?", { no: bout.round }) : t("Hapus partai ini?"), lines: [], yes: t("Ya, hapus"), no: t("Batal"), danger: true });
    if (!yes) return;
    try {
      await invoke("delete_team_bout", { boutId });
      await loadMatchData({ silent: true });
    } catch (err: any) {
      await tell(t("Partai belum bisa dihapus"), reason(err));
    }
  }

  async function handleAssignBoutAthletes(input: AssignBoutAthletesInput) {
    try {
      await invoke("assign_bout_athletes", { input });
      await loadMatchData({ silent: true });
    } catch (err: any) {
      await tell(t("Atlet partai belum tersimpan"), reason(err));
    }
  }

  // Errors go back to the finish modal (it shows them); success closes the window.
  async function handleFinishTeamMatch(winnerOverride?: string, allowUnplayed?: boolean) {
    if (!teamMatchInfo) return;
    await invoke("finish_team_match", {
      parentMatchId: teamMatchInfo.parent_match_id,
      winnerOverride: winnerOverride || null,
      allowUnplayed: !!allowUnplayed,
    });
    try {
      await emit("bracket_updated", {
        matchId: teamMatchInfo.parent_match_id,
        baganId,
      });
    } catch (_) {}
    await tell(t("Pertandingan beregu selesai"), t("Skor akhirnya sudah masuk ke bagan."));
    await handleCloseWindow();
  }

  /** "Reset control panel": every bout cleared, a decided team result undone (web too). */
  async function handleResetTeamMatch() {
    if (!teamMatchInfo) return;
    const boutIds = teamMatchInfo.bouts.map((b) => b.bout_id);
    await invoke("reset_team_match", { parentMatchId: teamMatchInfo.parent_match_id });
    for (const id of boutIds) clearLiveDraft(id);
    try {
      await emit("bracket_updated", { matchId: teamMatchInfo.parent_match_id, baganId });
    } catch (_) {}
    await loadMatchData({ followActiveBout: true, silent: true });
  }

  async function handleSaveMatchResult(input: SaveMatchInput, opts?: { keepOpen?: boolean }) {
    if (matchId === 0 && baganId === 0) {
      // Adhoc stateless match (not saved to database)
      if (!opts?.keepOpen) {
        await handleCloseWindow();
      }
      return;
    }
    try {
      await invoke("save_match_result", { input });
      clearLiveDraft(input.match_id);
      // Notify parent bracket window to reload data
      try {
        await emit("bracket_updated", {
          matchId: input.match_id,
          baganId: input.bagan_id,
        });
      } catch (emitErr) {
        console.warn("Emit bracket_updated failed:", emitErr);
      }
      if (typeof window !== "undefined" && (window as any).BroadcastChannel) {
        try {
          const bc = new BroadcastChannel("ambrilindo_live_sync");
          bc.postMessage({
            type: "bracket_updated",
            matchId: input.match_id,
            baganId: input.bagan_id,
          });
          bc.close();
        } catch (_) {}
      }
      if (teamMatchInfo?.is_team_match) {
        // Team match: reload the team score and move on to the next bout to play
        // (staying on the saved bout made the next save overwrite it)
        await loadMatchData({ followActiveBout: true, silent: true, keepTatami: true });
      } else if (opts?.keepOpen) {
        // Operator clicked "Simpan & Load Next Match": stay open and refresh bracket data
        // so newly-advanced bouts in later rounds are immediately available.
        await loadMatchData({ silent: true, keepTatami: true });
      } else {
        // Close this window after successful save for standard individual match
        await handleCloseWindow();
      }
    } catch (err: any) {
      // Operator tambahan whose LAN host is gone: the result cannot be saved, close the
      // window so the main window can leave the host.
      if (isClientMode() && !(await isHostReachable())) {
        await tell(t("Hasil partai TIDAK tersimpan"), t("Laptop utama tidak tersambung. Panel ini akan ditutup."));
        await handleCloseWindow();
        return;
      }
      await tell(t("Hasil partai belum tersimpan"), reason(err));
      throw err;
    }
  }

  /** Switches this Control Panel window in-place to another detail_bagan without closing or dropping the tatami claim. */
  async function handleLoadMatch(targetMatchId: number, targetBaganId: number) {
    if (!targetMatchId || !targetBaganId) return;
    overrideMatchId = targetMatchId;
    overrideBaganId = targetBaganId;

    if (typeof window !== "undefined") {
      try {
        const u = new URL(window.location.href);
        u.searchParams.set("matchId", String(targetMatchId));
        u.searchParams.set("baganId", String(targetBaganId));
        u.searchParams.set("tatami", String(tatamiNumber));
        u.searchParams.delete("isFestival");
        window.history.replaceState({}, "", u.pathname + u.search);
      } catch (_) {}
    }

    await loadMatchData({ followActiveBout: true, silent: true, keepTatami: true });

    try {
      const appWindow = getCurrentWebviewWindow();
      const titleSuffix = baganName ? ` - ${baganName}` : "";
      await appWindow.setTitle(t("Panel skor - Partai {no}{titleSuffix}", { no: currentMatch?.urutan ?? targetMatchId, titleSuffix }));
    } catch (_) {}
  }

  onMount(() => {
    loadMatchData();
  });
</script>

<div class="w-screen h-screen bg-[#0d0f12] overflow-hidden">
  {#if isLoading}
    <div class="w-full h-full flex flex-col items-center justify-center text-zinc-400 space-y-3">
      <div class="w-8 h-8 border-2 border-white border-t-transparent rounded-full animate-spin"></div>
      <span class="text-base font-semibold">{t("Membuka panel skor…")}</span>
    </div>
  {:else if errorMessage || !currentMatch}
    <div class="w-full h-full flex flex-col items-center justify-center text-red-400 p-6 text-center">
      <div class="w-12 h-12 rounded-full bg-red-500/10 border border-red-500/30 flex items-center justify-center mb-3">
        <svg class="w-6 h-6 text-red-400" fill="none" stroke="currentColor" viewBox="0 0 24 24">
          <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M12 9v2m0 4h.01m-6.938 4h13.856c1.54 0 2.502-1.667 1.732-3L13.732 4c-.77-1.333-2.694-1.333-3.464 0L3.34 16c-.77 1.333.192 3 1.732 3z" />
        </svg>
      </div>
      <h2 class="text-xl font-black text-white mb-1">
        {standbyTatami ? t("Tatami {number}", { number: standbyTatami }) : t("Panel skor tidak bisa dibuka")}
      </h2>
      <p class="text-base text-zinc-200 max-w-md mb-4">{errorMessage || t("Partai tidak ditemukan.")}</p>
      {#if standbyTatami}
        <div class="flex gap-2 mb-3">
          <button
            type="button"
            onclick={() => window.location.reload()}
            class="h-11 px-5 bg-white text-black hover:bg-zinc-200 font-bold text-sm rounded-xl shadow-md"
          >
            {t("Muat ulang")}
          </button>
          <a
            href={`/control-panel?matchId=0&baganId=0&isFestival=true&tatami=${standbyTatami}`}
            class="h-11 px-5 inline-flex items-center bg-white/[0.04] text-zinc-200 border border-white/[0.1] font-semibold text-sm rounded-xl"
          >
            {t("Partai festival")}
          </a>
        </div>
      {/if}
      <button
        type="button"
        onclick={handleCloseWindow}
        class="h-11 px-5 bg-[#1e2029] hover:bg-[#2b2d31] border border-white/10 text-white text-sm font-bold rounded-xl transition"
      >
        {typeof window !== "undefined" && !(window as any).__TAURI_INTERNALS__ ? t("Pilih layar lain") : t("Tutup jendela")}
      </button>
    </div>
  {:else}
    <ControlPanelView
      match={currentMatch}
      baganInfo={baganInfo}
      baganName={baganName}
      eventName={eventName}
      tatamiNumber={tatamiNumber}
      hostUrl={getHostBaseUrl()}
      logoMap={logoMap}
      teamMatchInfo={teamMatchInfo}
      allMatchesInBagan={allMatchesInBagan}
      onBack={handleCloseWindow}
      onSave={handleSaveMatchResult}
      onLoadMatch={handleLoadMatch}
      onRefreshTeam={() => loadMatchData({ silent: true, keepTatami: true })}
      onSwitchBout={handleSwitchBout}
      onAddBout={handleAddBout}
      onDeleteBout={handleDeleteBout}
      onAssignBoutAthletes={handleAssignBoutAthletes}
      onFinishTeamMatch={handleFinishTeamMatch}
      onResetTeamMatch={handleResetTeamMatch}
    />
  {/if}
</div>
