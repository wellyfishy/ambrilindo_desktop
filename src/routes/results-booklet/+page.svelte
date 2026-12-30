<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import { page } from "$app/stores";
  import ResultsBookletView from "$lib/components/ResultsBookletView.svelte";

  let eventId = $derived(
    parseInt($page.url.searchParams.get("event_id") || "1") || 1
  );
  let mode = $derived<"hasil" | "roster_bagan">(
    $page.url.searchParams.get("mode") === "roster_bagan" ? "roster_bagan" : "hasil"
  );
  let rosterSelection = $derived.by(() => {
    if (mode !== "roster_bagan") return null;
    const dayId = parseInt($page.url.searchParams.get("day_id") || "0", 10);
    const tatamiId = parseInt($page.url.searchParams.get("tatami_id") || "0", 10);
    return dayId > 0 && tatamiId > 0 ? { dayId, tatamiId } : null;
  });
</script>

<svelte:head>
  <title>{mode === "roster_bagan" ? t("Roster bagan") : t("Buku hasil turnamen")}</title>
</svelte:head>

<div class="h-screen w-screen overflow-hidden">
  <ResultsBookletView {eventId} {mode} {rosterSelection} />
</div>
