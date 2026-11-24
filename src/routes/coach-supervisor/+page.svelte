<script lang="ts">
  import { onMount } from "svelte";
  import { getHostBaseUrl } from "$lib/api_client";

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
      const ev = [...events].sort((a: any, b: any) => b.id - a.id)[0];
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
    } catch {
      status = "error";
    } finally {
      clearTimeout(timeout);
    }
  }

  onMount(load);
</script>

<div class="min-h-screen bg-[#0f1115] text-zinc-200 flex flex-col items-center justify-center p-4 font-sans select-none">
  <div class="w-full max-w-md bg-[#16181e] border border-white/10 rounded-2xl p-6 shadow-2xl text-center space-y-6">
    <div class="space-y-2">
      <div class="inline-flex items-center gap-2 px-3 py-1 rounded-full bg-red-500/10 border border-red-500/20 text-red-400 text-xs font-mono font-bold tracking-wider uppercase">
        <span class="w-2 h-2 rounded-full bg-red-500 animate-pulse"></span>
        <span>Ambrilindo VR Console</span>
      </div>
      <h1 class="text-xl font-black text-white uppercase tracking-tight">
        Pengawas Pelatih (Coach Supervisor)
      </h1>
      {#if eventName}
        <p class="text-xs font-semibold text-zinc-300">{eventName}</p>
      {/if}
      <p class="text-xs text-zinc-400">
        Pilih Tatami penugasan Anda untuk mengawasi dan mengajukan kartu Video Review (VR) pelatih:
      </p>
    </div>

    {#if status === "loading"}
      <div class="py-6 text-sm text-zinc-400">Menghubungkan ke meja utama…</div>
    {:else if status === "error"}
      <div class="py-4 space-y-3">
        <div class="text-sm text-rose-300 font-semibold">Tidak bisa terhubung ke meja pertandingan.</div>
        <button type="button" onclick={load} class="h-10 px-5 rounded-xl bg-white text-black font-black text-xs">Coba lagi</button>
      </div>
    {:else if status === "empty"}
      <div class="py-6 text-sm text-zinc-400">Belum ada event aktif di meja utama.</div>
    {:else if tatamis.length === 0}
      <div class="py-6 text-sm text-zinc-400">Event ini belum punya tatami.</div>
    {:else}
      <div class="grid grid-cols-2 gap-3">
        {#each tatamis as tNum}
          <a
            href="/coach-supervisor/{tNum}?event={eventId}"
            class="p-4 rounded-xl bg-white/[0.03] hover:bg-white/[0.08] border border-white/10 hover:border-amber-400/50 transition flex flex-col items-center justify-center gap-1.5 active:scale-95 group"
          >
            <span class="text-2xl font-black text-white group-hover:text-amber-400 font-mono">
              {tNum}
            </span>
            <span class="text-[11px] font-bold text-zinc-400 uppercase tracking-wider">
              TATAMI {tNum}
            </span>
          </a>
        {/each}
      </div>
    {/if}

    <div class="pt-4 border-t border-white/5 flex items-center justify-between text-[11px] text-zinc-500">
      <a href="/" class="hover:text-zinc-300 transition">← Kembali ke Beranda</a>
      <a href="/wasit-vr" class="text-amber-400 hover:underline">Panel Wasit VR →</a>
    </div>
  </div>
</div>
