<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  interface Props {
    finished?: number;
    total?: number;
    /** True when a 0-bout bracket already has a podium (e.g. direct bronze repechage). */
    completedFallback?: boolean;
    /** True when a bout in this bracket is currently live on a tatami (even at 0% finished). */
    isLive?: boolean;
    size?: number;
  }

  let {
    finished = 0,
    total = 0,
    completedFallback = false,
    isLive = false,
    size = 16,
  }: Props = $props();

  const RADIUS = 7.25;
  const CIRCUMFERENCE = 2 * Math.PI * RADIUS;

  let safeTotal = $derived(Math.max(0, Number(total) || 0));
  let safeFinished = $derived(
    safeTotal > 0 ? Math.min(safeTotal, Math.max(0, Number(finished) || 0)) : 0
  );
  let isComplete = $derived(
    (safeTotal > 0 && safeFinished >= safeTotal) || (safeTotal === 0 && completedFallback)
  );
  let ratio = $derived(
    isComplete ? 1 : safeTotal > 0 ? safeFinished / safeTotal : 0
  );
  let isInProgress = $derived(!isComplete && (ratio > 0 || isLive));
  let percent = $derived(Math.round(ratio * 100));
  let dashOffset = $derived(CIRCUMFERENCE * (1 - ratio));

  let trackColor = $derived.by(() => {
    if (isComplete) return "rgba(52, 211, 153, 0.28)";
    if (isInProgress) return "rgba(251, 191, 36, 0.28)";
    return "rgba(248, 113, 113, 0.42)";
  });

  let strokeColor = $derived.by(() => {
    if (isComplete) return "#34d399"; // emerald-400
    if (ratio > 0) return "#fbbf24"; // amber-400
    return "transparent";
  });

  let label = $derived.by(() => {
    if (safeTotal > 0) {
      return t("{safeFinished}/{safeTotal} partai selesai ({percent}%)", { safeFinished, safeTotal, percent });
    }
    if (completedFallback) {
      return t("Selesai (langsung podium)");
    }
    return t("Belum ada partai");
  });
</script>

<span
  class="inline-flex items-center justify-center shrink-0"
  style="width: {size}px; height: {size}px;"
  title={label}
  role="img"
  aria-label={label}
>
  <svg
    width={size}
    height={size}
    viewBox="0 0 20 20"
    fill="none"
    class="block overflow-visible"
    aria-hidden="true"
  >
    <!-- Subtle fill when complete -->
    {#if isComplete}
      <circle cx="10" cy="10" r={RADIUS} fill="rgba(52, 211, 153, 0.16)" />
    {/if}

    <!-- Background track ring -->
    <circle
      cx="10"
      cy="10"
      r={RADIUS}
      stroke={trackColor}
      stroke-width="2.3"
    />

    <!-- Progress arc (starts at 12 o'clock) -->
    {#if ratio > 0}
      <circle
        cx="10"
        cy="10"
        r={RADIUS}
        stroke={strokeColor}
        stroke-width="2.3"
        stroke-linecap="round"
        stroke-dasharray={CIRCUMFERENCE}
        stroke-dashoffset={dashOffset}
        transform="rotate(-90 10 10)"
        style="transition: stroke-dashoffset 260ms ease, stroke 200ms ease;"
      />
    {/if}

    <!-- Crisp micro checkmark inside the ring once 100% finished -->
    {#if isComplete}
      <path
        d="M7.15 10.25L9.1 12.15L13.05 8.15"
        stroke="#34d399"
        stroke-width="2.0"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
    {/if}
  </svg>
</span>
