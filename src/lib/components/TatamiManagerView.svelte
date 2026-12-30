<script lang="ts">
  import { t, withLanguage } from "$lib/i18n.svelte";
  import { onMount, onDestroy } from "svelte";
  import { invoke, withVenuePin } from "$lib/api_client";
  import { initLiveSync, subscribeLiveSync, subscribeBracketUpdates, subscribeRefereeUpdates } from "$lib/liveSync";
  import type { TatamiItem } from "$lib/types";
  import { dealChildren, glideMark, pop } from "$lib/motion";
  import DeleteDialog from "$lib/components/DeleteDialog.svelte";
  import Dialog, { FIELD, LABEL } from "$lib/components/Dialog.svelte";
  import { reason } from "$lib/eventData.svelte";
  import PageNote from "$lib/components/PageNote.svelte";
  import TatamiSkeleton from "$lib/components/TatamiSkeleton.svelte";

  interface Props {
    eventId: number;
    tatamis: TatamiItem[];
    /** The tatami of the chosen event are still being read; `tatamis` is the previous event's. */
    isLoading?: boolean;
    hostAddress: string;
    onRefreshTatamis: () => void;
    onShowToast: (msg: string) => void;
  }

  let {
    eventId,
    tatamis,
    isLoading = false,
    hostAddress,
    onRefreshTatamis,
    onShowToast,
  }: Props = $props();

  // Card menu (rename / delete) open for this tatami id
  let menuFor = $state<number | null>(null);

  // Filter & Search State
  let searchKeyword = $state("");
  let selectedStatusFilter = $state<"all" | "live" | "ready">("all");
  let selectedSort = $state<"tatami_asc" | "tatami_desc" | "live_first">("tatami_asc");

  // Pagination State
  let currentPage = $state(1);
  let pageSize = $state(50);

  // Modals State
  let isAddingModal = $state(false);
  let newTatamiNumber = $state<number>(1);
  let isSubmitting = $state(false);
  let addError = $state<string | null>(null);

  let editModalTatami = $state<TatamiItem | null>(null);
  let editTatamiNumber = $state<number>(1);
  let isEditing = $state(false);
  let editError = $state<string | null>(null);

  let tatamiToDelete = $state<TatamiItem | null>(null);
  let isDeleting = $state(false);
  let deleteError = $state("");

  // QR Code Modal State
  let qrModalTatami = $state<TatamiItem | null>(null);
  let qrRole = $state<"jury" | "lo-kata" | "operator" | "coach-supervisor" | "wasit-vr">("jury");
  const QR_ROLES: [typeof qrRole, string][] = $derived([["jury", t("Juri kata")], ["lo-kata", "LO"], ["operator", t("Panel skor")], ["coach-supervisor", t("Coach supervisor")], ["wasit-vr", t("Wasit VR")]]);
  let qrSvgContent = $state<string>("");
  let isLoadingQr = $state(false);
  let availableIps = $state<Array<{ name: string; ip: string; is_default: boolean }>>([]);
  let currentQrHost = $state<string>("");
  let activeVenuePin = $state<string | null>(null);

  let syncInterval: any = null;

  function buildQrTargetUrl(
    baseHost: string,
    tNum: number,
    role: "jury" | "lo-kata" | "operator" | "coach-supervisor" | "wasit-vr",
    pin: string | null = activeVenuePin
  ): string {
    const cleanHost = baseHost.replace(/\/$/, "");
    let url = `${cleanHost}/jury/${tNum}/`;
    if (role === "lo-kata") {
      url = `${cleanHost}/lo-kata/${tNum}/`;
    } else if (role === "coach-supervisor") {
      url = `${cleanHost}/coach-supervisor/${tNum}`;
    } else if (role === "wasit-vr") {
      url = `${cleanHost}/wasit-vr/${tNum}`;
    } else if (role === "operator") {
      url = `${cleanHost}/control-panel?tatami=${tNum}&event=${eventId}`;
    }
    return withLanguage(withVenuePin(url, pin));
  }

  let effectiveTatamis = $derived(tatamis ?? []);

  // KPI Metrics Calculation
  let totalTatamis = $derived(effectiveTatamis.length);
  let activeMatchesCount = $derived(effectiveTatamis.filter((t) => t.detail_bagan_id !== null).length);
  let readyCount = $derived(Math.max(0, totalTatamis - activeMatchesCount));

  // Filtered and Sorted Tatamis
  let filteredTatamis = $derived.by(() => {
    let result = [...effectiveTatamis];

    // Status Filter
    if (selectedStatusFilter === "live") {
      result = result.filter((t) => t.detail_bagan_id !== null);
    } else if (selectedStatusFilter === "ready") {
      result = result.filter((t) => t.detail_bagan_id === null);
    }

    // Search Keyword
    if (searchKeyword.trim()) {
      const q = searchKeyword.toLowerCase().trim();
      result = result.filter((t) => {
        const tNumStr = (t.tatami_number ?? "").toString();
        const baganStr = t.nama_bagan || (t.detail_bagan_id ? `partai ${t.detail_bagan_id} #${t.detail_bagan_id}` : "");
        return (
          tNumStr.includes(q) ||
          `tatami ${tNumStr}`.includes(q) ||
          baganStr.toLowerCase().includes(q)
        );
      });
    }

    // Sorting
    if (selectedSort === "tatami_asc") {
      result.sort((a, b) => (a.tatami_number ?? 0) - (b.tatami_number ?? 0));
    } else if (selectedSort === "tatami_desc") {
      result.sort((a, b) => (b.tatami_number ?? 0) - (a.tatami_number ?? 0));
    } else if (selectedSort === "live_first") {
      result.sort((a, b) => {
        const aLive = a.detail_bagan_id !== null ? 1 : 0;
        const bLive = b.detail_bagan_id !== null ? 1 : 0;
        if (bLive !== aLive) return bLive - aLive;
        return (a.tatami_number ?? 0) - (b.tatami_number ?? 0);
      });
    }

    return result;
  });

  // Pagination
  let totalPages = $derived(Math.max(1, Math.ceil(filteredTatamis.length / pageSize)));
  let paginatedTatamis = $derived(
    filteredTatamis.slice((currentPage - 1) * pageSize, currentPage * pageSize)
  );

  // Create Tatami Modal
  function openAddModal() {
    const maxNum = effectiveTatamis.length > 0 ? Math.max(...effectiveTatamis.map((t) => t.tatami_number || 0)) : 0;
    newTatamiNumber = maxNum + 1;
    addError = null;
    isAddingModal = true;
  }

  async function handleAddTatami() {
    if (!eventId || newTatamiNumber < 1) return;
    isSubmitting = true;
    addError = null;
    try {
      await invoke("create_tatami", {
        eventId,
        tatamiNumber: newTatamiNumber,
      });

      isAddingModal = false;
      onRefreshTatamis();
      onShowToast(t("Tatami {number} ditambahkan", { number: newTatamiNumber }));
    } catch (err: any) {
      addError = reason(err);
    } finally {
      isSubmitting = false;
    }
  }

  // Edit Tatami Modal
  function openEditModal(tatami: TatamiItem) {
    editModalTatami = tatami;
    editTatamiNumber = tatami.tatami_number ?? 1;
    editError = null;
    isEditing = false;
  }

  async function handleSaveEditTatami() {
    if (!editModalTatami || editTatamiNumber < 1) return;
    isEditing = true;
    editError = null;
    try {
      await invoke("update_tatami_number", {
        tatamiId: editModalTatami.id,
        newNumber: editTatamiNumber,
      });

      const updatedNum = editTatamiNumber;
      editModalTatami = null;
      onRefreshTatamis();
      onShowToast(t("Nomornya sekarang Tatami {number}", { number: updatedNum }));
    } catch (err: any) {
      editError = reason(err);
    } finally {
      isEditing = false;
    }
  }

  // Single Delete Tatami
  function promptDeleteTatami(tatami: TatamiItem) {
    deleteError = "";
    tatamiToDelete = tatami;
  }

  async function confirmDeleteTatami() {
    if (!tatamiToDelete) return;
    isDeleting = true;
    deleteError = "";
    try {
      await invoke("delete_tatami", { tatamiId: tatamiToDelete.id });

      const deletedNum = tatamiToDelete.tatami_number;
      tatamiToDelete = null;
      onRefreshTatamis();
      onShowToast(t("Tatami {number} dihapus", { number: deletedNum }));
    } catch (err: any) {
      deleteError = reason(err);
    } finally {
      isDeleting = false;
    }
  }

  // QR Code Access Modal
  async function openQrModal(tatami: TatamiItem, defaultRole: "jury" | "lo-kata" | "operator" | "coach-supervisor" | "wasit-vr" = "jury") {
    qrModalTatami = tatami;
    qrRole = defaultRole;
    if (!currentQrHost) {
      currentQrHost = hostAddress;
    }
    try {
      if (typeof window !== "undefined" && (window as any).__TAURI_INTERNALS__) {
        availableIps = await invoke("get_available_ips");
      }
    } catch (_) {}
    await updateQrCode();
  }

  async function updateQrCode() {
    if (!qrModalTatami) return;
    const tNum = qrModalTatami.tatami_number ?? 1;
    const baseHost = currentQrHost || hostAddress;

    try {
      if (typeof window !== "undefined" && (window as any).__TAURI_INTERNALS__) {
        activeVenuePin = await invoke<string | null>("get_venue_pin");
      }
    } catch (_) {}

    const targetUrl = buildQrTargetUrl(baseHost, tNum, qrRole, activeVenuePin);

    isLoadingQr = true;
    try {
      if (typeof window !== "undefined" && (window as any).__TAURI_INTERNALS__) {
        qrSvgContent = await invoke<string>("generate_qr_svg", { url: targetUrl });
      } else {
        qrSvgContent = "";
      }
    } catch (_) {
      qrSvgContent = "";
    } finally {
      isLoadingQr = false;
    }
  }

  async function copyTargetUrl() {
    if (!qrModalTatami) return;
    const tNum = qrModalTatami.tatami_number ?? 1;
    const baseHost = currentQrHost || hostAddress;
    try {
      if (typeof window !== "undefined" && (window as any).__TAURI_INTERNALS__) {
        activeVenuePin = await invoke<string | null>("get_venue_pin");
      }
    } catch (_) {}
    const targetUrl = buildQrTargetUrl(baseHost, tNum, qrRole, activeVenuePin);
    try {
      await navigator.clipboard.writeText(targetUrl);
      onShowToast(t("Alamat {role} Tatami {number} disalin", { role: QR_ROLES.find(([r]) => r === qrRole)?.[1], number: tNum }));
    } catch {
      onShowToast(t("Alamat belum tersalin. Pilih alamatnya lalu tekan Ctrl+C."));
    }
  }

  // Stop the match running on a tatami (operator left, laptop crashed, LIVE badge stuck)
  let stopTarget = $state<TatamiItem | null>(null);
  let isStopping = $state(false);
  let stopError = $state("");

  async function confirmStopTatami() {
    const it = stopTarget;
    if (!it || isStopping) return;
    isStopping = true;
    stopError = "";
    try {
      await invoke("clear_tatami_running", { tatami: it.tatami_number ?? 1, eventId });
      onShowToast(t("Tatami {number} dihentikan", { number: it.tatami_number ?? 1 }));
      stopTarget = null;
      onRefreshTatamis();
    } catch (err: any) {
      stopError = reason(err);
    } finally {
      isStopping = false;
    }
  }

  onMount(() => {
    // Initial fetch
    onRefreshTatamis();

    initLiveSync(hostAddress);
    const unsubLive = subscribeLiveSync(() => {
      onRefreshTatamis();
    });
    const unsubBracket = subscribeBracketUpdates(() => {
      onRefreshTatamis();
    });
    const unsubReferee = subscribeRefereeUpdates(() => {
      onRefreshTatamis();
    });

    return () => {
      unsubLive();
      unsubBracket();
      unsubReferee();
    };
  });

  onDestroy(() => {
    if (syncInterval) clearInterval(syncInterval);
  });
</script>

<div class="h-full flex flex-col p-6 select-none bg-[#14161b] text-zinc-200 overflow-hidden font-sans relative">
  <!-- How it stands now, and the one thing to add -->
  <div class="flex items-center justify-between gap-4 shrink-0">
    <p class="text-base text-zinc-300 font-semibold tabular-nums" class:invisible={isLoading} role="status">
      {#if totalTatamis > 0}
        <span class={activeMatchesCount > 0 ? "text-amber-300" : ""}>{t("{n} sedang tanding", { n: activeMatchesCount })}</span>
        <span class="text-zinc-400" aria-hidden="true"> · </span>
        <span>{t("{n} siap", { n: readyCount })}</span>
      {/if}
    </p>

    <button
      onclick={openAddModal}
      class="h-10 px-4 bg-white text-black hover:bg-zinc-200 font-bold text-sm rounded-xl shadow-md transition-colors flex items-center gap-2 cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/60"
    >
      <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M12 4.5v15m7.5-7.5h-15" /></svg>
      <span>{t("Tambah tatami")}</span>
    </button>
  </div>

  <!-- Filter pills only when the venue has many tatami -->
  {#if totalTatamis > 8 && !isLoading}
    <div class="flex flex-wrap items-center gap-1.5 mt-4 shrink-0" role="radiogroup" aria-label={t("Filter status tatami")}>
      {#each [["all", t("Semua ({n})", { n: totalTatamis })], ["live", t("Sedang tanding ({n})", { n: activeMatchesCount })], ["ready", t("Siap ({n})", { n: readyCount })]] as [value, label]}
        <button
          type="button"
          role="radio"
          aria-checked={selectedStatusFilter === value}
          onclick={() => (selectedStatusFilter = value as "all" | "live" | "ready")}
          class="relative isolate px-3 py-1.5 rounded-lg text-xs font-semibold transition-colors border cursor-pointer {selectedStatusFilter === value
            ? 'text-black border-transparent'
            : 'bg-[#181a20] text-zinc-400 border-white/[0.08] hover:border-white/20 hover:text-white'}"
        >
          {label}
          <span class="mark bg-white" use:glideMark={{ group: "tatami-status", on: selectedStatusFilter === value }} aria-hidden="true"></span>
        </button>
      {/each}
    </div>
  {/if}

  <!-- Tatami cards -->
  <div class="relative flex-1 min-h-0 overflow-y-auto mt-4 -mx-1 px-1 pb-2" aria-busy={isLoading}>
    {#if isLoading}
      <TatamiSkeleton count={totalTatamis} />
    {:else if filteredTatamis.length === 0}
      <div class="h-full min-h-[240px] flex flex-col items-center justify-center text-center gap-3 rounded-2xl border border-white/[0.08] bg-[#181a20] p-8">
        {#if totalTatamis === 0}
          <PageNote title={t("Belum ada tatami")} icon="M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM13 13h7v7h-7z">
            <button type="button" onclick={openAddModal} class="h-10 px-4 bg-white text-black hover:bg-zinc-200 font-bold text-sm rounded-xl shadow-md cursor-pointer">{t("Tambah tatami")}</button>
          </PageNote>
        {:else}
          <p class="text-sm text-zinc-400">{t("Tidak ada tatami dengan status ini")}</p>
        {/if}
      </div>
    {:else}
      <div use:dealChildren={selectedStatusFilter} class="grid gap-3" style="grid-template-columns: repeat(auto-fill, minmax(310px, 1fr));">
        {#each filteredTatamis as tatami (tatami.id)}
          {@const tNum = tatami.tatami_number ?? 1}
          {@const live = tatami.detail_bagan_id !== null && tatami.detail_bagan_id !== undefined}
          <article
            aria-label={t("Tatami {number}", { number: tNum })}
            class="relative rounded-2xl bg-[#181a20] border p-4 flex flex-col gap-4 shadow-lg transition-colors duration-150 {live ? 'border-amber-500/35 hover:border-amber-400/70' : 'border-white/[0.08] hover:border-white/30'} hover:bg-[#1d2027]"
          >
            <div class="flex items-start gap-3">
              <div class="w-12 h-12 rounded-xl bg-white/[0.05] border border-white/[0.1] flex items-center justify-center font-mono font-black text-2xl text-white tabular-nums shrink-0">
                {tNum}
              </div>
              <div class="flex-1 min-w-0">
                {#if live}
                  <span in:pop class="inline-flex items-center gap-1.5 px-2 py-0.5 rounded-md text-xs font-semibold bg-amber-500/15 text-amber-300 border border-amber-500/30">
                    <svg class="w-3 h-3" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M8 5v14l11-7z" /></svg>
                    {t("Sedang tanding")}
                  </span>
                  <p class="mt-1.5 text-sm text-white font-semibold truncate" title={tatami.nama_bagan || ""}>
                    {tatami.nama_bagan || t("Partai berjalan")}
                  </p>
                  <p class="text-xs text-zinc-400 font-mono tabular-nums">{t("Partai {no}", { no: tatami.urutan ?? tatami.detail_bagan_id })}</p>
                  <div class="mt-2 space-y-1 text-xs">
                    <div class="flex items-center gap-1.5 min-w-0">
                      <span class="w-1.5 h-1.5 rounded-full bg-red-500 shrink-0"></span>
                      <span class="text-zinc-100 font-semibold truncate">{tatami.atlet1_nama || t("BYE")}</span>
                      {#if tatami.atlet1_kontingen}<span class="text-zinc-400 truncate">{tatami.atlet1_kontingen}</span>{/if}
                    </div>
                    <div class="flex items-center gap-1.5 min-w-0">
                      <span class="w-1.5 h-1.5 rounded-full bg-blue-500 shrink-0"></span>
                      <span class="text-zinc-100 font-semibold truncate">{tatami.atlet2_nama || t("BYE")}</span>
                      {#if tatami.atlet2_kontingen}<span class="text-zinc-400 truncate">{tatami.atlet2_kontingen}</span>{/if}
                    </div>
                  </div>
                {:else}
                  <span in:pop class="inline-flex items-center gap-1.5 px-2 py-0.5 rounded-md text-xs font-semibold bg-emerald-500/10 text-emerald-300 border border-emerald-500/25">
                    <svg class="w-3 h-3" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="3" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M5 13l4 4L19 7" /></svg>
                    {t("Siap")}
                  </span>
                  <p class="mt-1.5 text-sm text-zinc-400">{t("Belum ada partai berjalan")}</p>
                {/if}
              </div>

              <!-- Card menu (rename / delete) -->
              <div class="relative shrink-0">
                <button
                  type="button"
                  onclick={() => (menuFor = menuFor === tatami.id ? null : tatami.id)}
                  aria-haspopup="menu"
                  aria-expanded={menuFor === tatami.id}
                  aria-label={t("Menu tatami {number}", { number: tNum })}
                  class="w-8 h-8 rounded-lg text-zinc-400 hover:text-white hover:bg-white/[0.08] flex items-center justify-center transition cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/40"
                >
                  <svg class="w-4 h-4" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><circle cx="12" cy="5" r="1.8" /><circle cx="12" cy="12" r="1.8" /><circle cx="12" cy="19" r="1.8" /></svg>
                </button>
                {#if menuFor === tatami.id}
                  <button type="button" class="fixed inset-0 z-30 cursor-default" tabindex="-1" aria-label={t("Tutup menu")} onclick={() => (menuFor = null)}></button>
                  <div role="menu" class="absolute right-0 top-9 z-40 w-44 bg-[#14161b] border border-white/[0.14] rounded-xl shadow-2xl p-1">
                    <button
                      type="button"
                      role="menuitem"
                      onclick={() => {
                        menuFor = null;
                        openEditModal(tatami);
                      }}
                      class="w-full text-left px-3 py-2 rounded-lg text-sm text-zinc-200 hover:bg-white/[0.06] hover:text-white transition cursor-pointer"
                    >
                      {t("Ubah nomor")}
                    </button>
                    <button
                      type="button"
                      role="menuitem"
                      onclick={() => {
                        menuFor = null;
                        promptDeleteTatami(tatami);
                      }}
                      class="w-full text-left px-3 py-2 rounded-lg text-sm text-rose-300 hover:bg-rose-500/10 transition cursor-pointer"
                    >
                      {t("Hapus tatami")}
                    </button>
                  </div>
                {/if}
              </div>
            </div>

            {#if live}
              <button
                type="button"
                onclick={() => (stopTarget = tatami)}
                class="h-9 px-3 rounded-lg bg-rose-500/10 hover:bg-rose-500/20 text-rose-300 border border-rose-500/30 text-xs font-semibold transition-colors flex items-center justify-center gap-1.5 cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-rose-300/50"
              >
                <svg class="w-3.5 h-3.5" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><rect x="6" y="6" width="12" height="12" rx="1.5" /></svg>
                {t("Hentikan")}
              </button>
            {/if}

            <!-- Venue access: icons, the name slides out on hover (`.reveal` in app.css) -->
            <div class="flex flex-wrap items-center gap-1.5 pt-3 border-t border-white/[0.06]">
              <a
                href="{hostAddress}/scoreboard?tatami={tNum}&event={eventId}"
                target="_blank"
                class="reveal bg-emerald-500/10 hover:bg-emerald-500/25 text-emerald-300 border-emerald-500/30 focus-visible:ring-emerald-300/50"
                aria-label={t("Scoreboard tatami {number}", { number: tNum })}
              >
                <svg class="w-[18px] h-[18px] shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M3 5h18v12H3zM8 21h8M12 17v4" /></svg>
                <span class="reveal-label"><span>{t("Scoreboard")}</span></span>
              </a>
              <a
                href="{hostAddress}/control-panel?tatami={tNum}&event={eventId}"
                target="_blank"
                class="reveal bg-white/[0.04] hover:bg-white/[0.12] text-zinc-200 hover:text-white border-white/[0.1] focus-visible:ring-white/40"
                aria-label={t("Panel skor tatami {number}", { number: tNum })}
              >
                <svg class="w-[18px] h-[18px] shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M4 6h7m4 0h5M4 12h3m4 0h9M4 18h9m4 0h3M13 4v4M9 10v4M15 16v4" /></svg>
                <span class="reveal-label"><span>{t("Panel skor")}</span></span>
              </a>
              <a
                href="{hostAddress}/jury/{tNum}/"
                target="_blank"
                class="reveal bg-white/[0.04] hover:bg-white/[0.12] text-zinc-200 hover:text-white border-white/[0.1] focus-visible:ring-white/40"
                aria-label={t("Juri tatami {number}", { number: tNum })}
              >
                <svg class="w-[18px] h-[18px] shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M16 11l2 2 4-4M2 21v-2a4 4 0 014-4h6a4 4 0 014 4v2M9 11a4 4 0 100-8 4 4 0 000 8z" /></svg>
                <span class="reveal-label"><span>{t("Juri")}</span></span>
              </a>
              <button
                type="button"
                onclick={() => openQrModal(tatami, "jury")}
                class="reveal ml-auto cursor-pointer bg-white/[0.04] hover:bg-white/[0.12] text-zinc-200 hover:text-white border-white/[0.1] focus-visible:ring-white/40"
                aria-label={t("QR untuk tablet tatami {number}", { number: tNum })}
              >
                <svg class="w-[18px] h-[18px] shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" d="M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h2v2h-2zM18 18h2v2h-2zM14 18h2v2h-2zM18 14h2v2h-2z" /></svg>
                <span class="reveal-label"><span>{t("QR tablet")}</span></span>
              </button>
            </div>
          </article>
        {/each}
      </div>
    {/if}
  </div>

  {#if stopTarget}
    {@const st = stopTarget}
    <DeleteDialog
      name="Tatami {st.tatami_number ?? 1}"
      verb={[t("Hentikan"), t("Menghentikan…")]}
      lost={[t("{bagan}, partai {no}: skor yang belum disimpan", { bagan: st.nama_bagan || t("Partai berjalan"), no: st.urutan ?? st.detail_bagan_id })]}
      kept={[t("Partainya bisa dimulai lagi")]}
      busy={isStopping}
      error={stopError}
      onclose={() => (stopTarget = null)}
      onconfirm={confirmStopTatami}
    />
  {/if}

  {#if isAddingModal}
    <Dialog title={t("Tambah tatami")} submit={t("Simpan")} width="max-w-sm" busy={isSubmitting} disabled={!(newTatamiNumber >= 1)} error={addError ?? ""} onclose={() => (isAddingModal = false)} onsubmit={handleAddTatami}>
      <label for="tatami-num-input" class={LABEL}>{t("Nomor tatami")}</label>
      <input id="tatami-num-input" data-first type="number" min="1" bind:value={newTatamiNumber} class="{FIELD} tabular-nums" />
    </Dialog>
  {/if}

  {#if editModalTatami}
    <Dialog title={t("Ubah nomor tatami")} submit={t("Simpan")} width="max-w-sm" busy={isEditing} disabled={!(editTatamiNumber >= 1)} error={editError ?? ""} onclose={() => (editModalTatami = null)} onsubmit={handleSaveEditTatami}>
      <label for="edit-tatami-num-input" class={LABEL}>{t("Nomor tatami")}</label>
      <input id="edit-tatami-num-input" data-first type="number" min="1" bind:value={editTatamiNumber} class="{FIELD} tabular-nums" />
    </Dialog>
  {/if}

  {#if tatamiToDelete}
    <DeleteDialog
      name="Tatami {tatamiToDelete.tatami_number}"
      lost={[t("Jadwal dan wasit di tatami ini")]}
      kept={[t("Bagan dan hasilnya")]}
      busy={isDeleting}
      error={deleteError}
      onclose={() => (tatamiToDelete = null)}
      onconfirm={confirmDeleteTatami}
    />
  {/if}

  {#if qrModalTatami}
    {@const tNum = qrModalTatami.tatami_number ?? 1}
    {@const targetUrl = buildQrTargetUrl(currentQrHost || hostAddress, tNum, qrRole, activeVenuePin)}
    <Dialog title={t("QR Tatami {number}", { number: tNum })} onclose={() => (qrModalTatami = null)}>
      <div class="space-y-4">
        <div role="group" aria-label={t("Dibuka sebagai")} class="grid grid-cols-2 gap-1 p-1 bg-[#111215] rounded-xl border border-white/[0.1]">
          {#each QR_ROLES as [role, name] (role)}
            <button
              type="button"
              data-first={qrRole === role ? "" : undefined}
              aria-pressed={qrRole === role}
              onclick={() => {
                qrRole = role;
                updateQrCode();
              }}
              class="h-10 px-2 rounded-lg text-sm font-semibold transition-colors cursor-pointer last:col-span-2 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/50 {qrRole === role ? 'bg-white text-black' : 'text-zinc-300 hover:text-white hover:bg-white/[0.08]'}"
            >
              {name}
            </button>
          {/each}
        </div>

        {#if availableIps.length > 1}
          <div>
            <label for="qr-network" class={LABEL}>{t("Jaringan")}</label>
            <select
              id="qr-network"
              value={currentQrHost.replace(/^https?:\/\//, "").replace(/:\d+.*$/, "")}
              onchange={(e) => {
                currentQrHost = `http://${e.currentTarget.value}:8000`;
                updateQrCode();
              }}
              class="{FIELD} cursor-pointer"
            >
              {#each availableIps as item}
                <option value={item.ip}>{item.name} ({item.ip})</option>
              {/each}
            </select>
          </div>
        {/if}

        <div class="w-52 h-52 mx-auto rounded-xl flex items-center justify-center {qrSvgContent ? 'bg-white p-3' : 'bg-white/[0.04] border border-white/[0.1] p-4'}" aria-busy={isLoadingQr}>
          {#if qrSvgContent}
            <div role="img" aria-label={t("QR {role} Tatami {number}", { role: QR_ROLES.find(([r]) => r === qrRole)?.[1], number: tNum })}>{@html qrSvgContent}</div>
          {:else if !isLoadingQr}
            <p class="text-sm text-zinc-300 text-center">{t("Ketik alamat di bawah ini di tablet")}</p>
          {/if}
        </div>

        <p class="px-3.5 py-3 bg-[#111215] border border-white/[0.1] rounded-xl text-sm font-semibold text-white text-center break-all select-all">{targetUrl}</p>

        <div class="grid grid-cols-2 gap-2">
          <a href={targetUrl} target="_blank" class="h-10 px-4 bg-white/[0.04] text-zinc-200 border border-white/[0.1] font-semibold text-sm rounded-xl hover:bg-white/[0.08] hover:text-white transition-colors flex items-center justify-center focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/50">{t("Buka di sini")}</a>
          <button type="button" onclick={copyTargetUrl} class="h-10 px-4 bg-white text-black hover:bg-zinc-200 font-bold text-sm rounded-xl shadow-md transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/60">{t("Salin alamat")}</button>
        </div>
      </div>
    </Dialog>
  {/if}
</div>
