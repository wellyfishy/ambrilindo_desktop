<!-- Entry of an arena screen without a tatami in its address: pick the tatami of the newest event. -->
<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import { onMount } from "svelte";
  import { getHostBaseUrl } from "$lib/api_client";
  import { openEvent, type ListedEvent } from "$lib/openEvent";

  interface Props {
    /** whose screen, e.g. "Juri kata" */
    role: string;
    /** address before the tatami, e.g. "/jury" */
    path: string;
  }
  let { role, path }: Props = $props();

  let eventName = $state("");
  let eventId = $state<number | null>(null);
  let tatamis = $state<number[]>([]);
  let status = $state<"loading" | "ready" | "empty" | "error">("loading");

  async function load() {
    status = "loading";
    const controller = new AbortController();
    const timeout = setTimeout(() => controller.abort(), 5000);
    try {
      const base = getHostBaseUrl();
      const evRes = await fetch(`${base}/api/events`, { cache: "no-store", signal: controller.signal });
      if (!evRes.ok) throw new Error("events http");
      const events = (await evRes.json())?.data || [];
      if (events.length === 0) {
        eventName = "";
        eventId = null;
        tatamis = [];
        status = "empty";
        return;
      }
      const ev = openEvent(events as ListedEvent[])!;
      eventName = ev.nama_event || "";
      eventId = ev.id;
      const tRes = await fetch(`${base}/api/tatamis/${ev.id}`, { cache: "no-store", signal: controller.signal });
      if (!tRes.ok) throw new Error("tatamis http");
      const list = (await tRes.json())?.data || [];
      tatamis = list
        .map((t: any) => Number(t.tatami_number))
        .filter((n: number) => n > 0)
        .sort((a: number, b: number) => a - b);
      status = "ready";
    } catch (_) {
      status = "error";
    } finally {
      clearTimeout(timeout);
    }
  }

  onMount(load);
</script>

<svelte:head>
  <title>{t("{role} • Pilih tatami", { role })}</title>
  <meta name="viewport" content="width=device-width, initial-scale=1.0" />
</svelte:head>

<div class="fixed inset-0 overflow-y-auto bg-[#0c0e12] text-zinc-100 font-sans select-none touch-manipulation">
  <div class="min-h-full max-w-lg mx-auto flex flex-col justify-center gap-6 p-5">
    <div class="text-center">
      <h1 class="text-2xl font-black text-white">{role}</h1>
      {#if eventName}<div class="text-sm font-semibold text-zinc-300 mt-1">{eventName}</div>{/if}
    </div>

    {#if status === "ready" && tatamis.length > 0}
      <div class="grid grid-cols-2 gap-3">
        {#each tatamis as it (it)}
          <a
            href="{path}/{it}?event={eventId}"
            class="rounded-2xl py-6 bg-[#16181f] border-2 border-white/10 hover:border-white/40 active:scale-95 transition flex flex-col items-center gap-1.5 focus-visible:outline-none focus-visible:border-white"
          >
            <span class="text-sm font-bold text-zinc-300">{t("Tatami")}</span>
            <span class="text-5xl font-black tabular-nums text-white leading-none">{it}</span>
          </a>
        {/each}
      </div>
    {:else if status === "loading"}
      <div class="grid grid-cols-2 gap-3" role="status" aria-label={t("Membuka daftar tatami")}>
        {#each [1, 2, 3, 4] as n (n)}<div class="h-[124px] rounded-2xl bg-white/[0.05] animate-pulse motion-reduce:animate-none"></div>{/each}
      </div>
    {:else}
      <div class="rounded-2xl bg-[#16181f] border border-white/10 p-6 text-center flex flex-col items-center gap-4">
        <div class="text-base font-bold text-white">
          {status === "error" ? t("Belum tersambung ke laptop utama") : status === "empty" ? t("Belum ada event") : t("Event ini belum punya tatami")}
        </div>
        <button type="button" onclick={load} class="h-12 px-6 rounded-xl bg-white hover:bg-zinc-200 active:scale-95 text-black font-black text-sm transition cursor-pointer">{t("Coba lagi")}</button>
      </div>
    {/if}

    <a href="/" class="self-center h-11 px-4 rounded-xl inline-flex items-center gap-2 text-sm font-bold text-zinc-300 hover:text-white hover:bg-white/[0.06] transition">
      <svg class="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M10 19l-7-7m0 0l7-7m-7 7h18" /></svg>
      {t("Pilih layar lain")}
    </a>
  </div>
</div>
