<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import { onMount } from "svelte";
  import { invoke, isClientMode } from "$lib/api_client";
  import { pop } from "$lib/motion";
  import { portal } from "$lib/portal";
  import type { NetworkInfo } from "$lib/types";
  import DevicesDialog from "./DevicesDialog.svelte";

  /** Whether tablets and other laptops can connect; opens the QR code for them. */
  let { open = $bindable(false), small = false, onchange }: { open?: boolean; small?: boolean; onchange?: (running: boolean, info: NetworkInfo | null) => void } = $props();

  const client = isClientMode();
  let running = $state<boolean | null>(null);

  async function check() {
    // On a remote device this asks the host over the LAN: no answer means the host (or the
    // network) is down, and the badge must say so.
    try {
      running = await invoke<boolean>("get_server_status");
    } catch {
      running = false;
    }
  }

  onMount(() => {
    void check();
    const clock = setInterval(check, 5000);
    return () => clearInterval(clock);
  });

  const label = $derived(client ? (running ? t("Tersambung") : t("Terputus")) : running ? t("Siap disambungkan") : t("Laptop ini saja"));
  const tone = $derived(running ? "good" : client ? "bad" : "off");
  const TONE = {
    good: "bg-emerald-500/10 hover:bg-emerald-500/20 border-emerald-500/40 text-emerald-200",
    bad: "bg-rose-500/15 hover:bg-rose-500/25 border-rose-500/50 text-rose-200",
    off: "bg-white/[0.04] hover:bg-white/[0.08] border-white/[0.1] text-zinc-200",
  };
  const DOT = { good: "bg-emerald-400", bad: "bg-rose-400", off: "bg-zinc-500" };
</script>

{#if running !== null}
  <button
    type="button"
    onclick={() => (open = true)}
    aria-label={t("{label}. Sambungkan perangkat", { label })}
    class="{small ? 'h-9 text-[13px]' : 'h-10 text-sm'} px-3.5 rounded-xl border flex items-center gap-2 font-semibold whitespace-nowrap transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/50 {TONE[tone]}"
  >
    <span class="w-2 h-2 rounded-full shrink-0 {DOT[tone]}"></span>
    {#key label}<span in:pop>{label}</span>{/key}
  </button>
{/if}

{#if open}
  <!-- outside the top bar, whose own layer would keep the dialog under the sidebar -->
  <div use:portal>
    <DevicesDialog
      onclose={() => (open = false)}
      onchange={(now, info) => {
        running = now;
        onchange?.(now, info);
      }}
    />
  </div>
{/if}
