<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  /** The part of "Susun otomatis" that is rarely changed: minutes, bracket, rest, days. */
  import { AGE_LABEL, DURATION_PRESETS, type AgeGroup } from "$lib/roster_scheduler";
  import { PIN_GROUPS, type RosterSettings } from "$lib/roster_settings";

  interface Props {
    settings: RosterSettings;
    dayCount: number;
    onchange: () => void;
  }
  let { settings = $bindable(), dayCount, onchange }: Props = $props();

  const field = "w-full h-11 bg-[#14161b] text-white text-sm px-3 rounded-xl border border-white/10 outline-none focus:border-white";
  const caption = "block text-sm font-semibold text-zinc-200 space-y-1.5";
  const groupName = (g: string) => (g === "FESTIVAL" ? t("Festival") : AGE_LABEL[g as AgeGroup]);
  /** An emptied or impossible number keeps the last good one. */
  function number(value: string, min: number, max: number, set: (n: number) => void) {
    const n = parseFloat(value.replace(",", "."));
    if (Number.isFinite(n) && n >= min && n <= max) set(n);
    onchange();
  }
</script>

<div class="grid grid-cols-2 gap-3">
  <label class={caption}>{t("Istirahat siang mulai")} <input type="time" bind:value={settings.lunchStart} {onchange} class={field} /></label>
  <label class={caption}>{t("Istirahat siang selesai")} <input type="time" bind:value={settings.lunchEnd} {onchange} class={field} /></label>
  <label class={caption}
    >{t("Jeda antar nomor tanding (menit)")}
    <input type="number" min="0" max="60" value={settings.changeoverMin} onchange={(e) => number(e.currentTarget.value, 0, 60, (n) => (settings.changeoverMin = n))} class={field} /></label
  >
  <label class={caption}
    >{t("Istirahat atlet (menit)")}
    <input type="number" min="0" max="180" value={settings.restMin} onchange={(e) => number(e.currentTarget.value, 0, 180, (n) => (settings.restMin = n))} class={field} /></label
  >
  <label class={caption}
    >{t("Sistem juara 3")}
    <select bind:value={settings.openBracket} {onchange} class={field}>
      <option value="SINGLE_ELIM_SHARED_BRONZE">{t("Juara 3 bersama")}</option>
      <option value="SINGLE_ELIM_BRONZE_MATCH">{t("Perebutan juara 3")}</option>
      <option value="WKF_REPECHAGE">{t("Repechage WKF")}</option>
    </select></label
  >
  <label class={caption}
    >{t("Zona waktu")}
    <select bind:value={settings.timezoneLabel} {onchange} class={field}>
      <option value="WIB">WIB</option>
      <option value="WITA">WITA</option>
      <option value="WIT">WIT</option>
    </select></label
  >
</div>

{#if dayCount > 1}
  <div class="space-y-2">
    <label class={caption}
      >{t("Pembagian hari")}
      <select bind:value={settings.dayGroupingMode} {onchange} class={field}>
        <option value="AGE_COHORT">{t("Satu kelompok umur selesai di satu hari")}</option>
        <option value="DISCIPLINE_FIRST">{t("Festival, lalu kata, lalu kumite")}</option>
      </select></label
    >
    <div class="grid grid-cols-2 gap-3">
      {#each PIN_GROUPS as group (group)}
        <label class={caption}
          >{groupName(group)}
          <select
            value={settings.pins[group] ?? 0}
            onchange={(e) => {
              const day = +e.currentTarget.value;
              if (day > 0) settings.pins[group] = day;
              else delete settings.pins[group];
              onchange();
            }}
            class={field}
          >
            <option value={0}>{t("Hari otomatis")}</option>
            {#each Array.from({ length: dayCount }, (_, i) => i + 1) as day}<option value={day}>{t("Tetapkan di Hari {day}", { day })}</option>{/each}
          </select></label
        >
      {/each}
    </div>
  </div>
{/if}

<div class="space-y-2">
  <span class="block text-sm font-bold text-zinc-200">{t("Menit per partai")}</span>
  <div class="grid grid-cols-2 gap-3">
    {#each DURATION_PRESETS as preset (preset.key)}
      <label class={caption}
        >{preset.label}
        <input
          type="number"
          min="0.5"
          max="60"
          step="0.5"
          value={settings.minutesPerMatch[preset.key]}
          onchange={(e) => number(e.currentTarget.value, 0.5, 60, (n) => (settings.minutesPerMatch[preset.key] = n))}
          class={field}
        /></label
      >
    {/each}
  </div>
</div>
