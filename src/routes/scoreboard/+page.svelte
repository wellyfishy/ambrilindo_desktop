<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  // Arena TV scoreboard page. Receives the tatami's live state (Tauri IPC on the
  // host, LAN WebSocket on other devices, BroadcastChannel between windows) and
  // hands every message to the shared ScoreboardDisplay template, which is also
  // used for the preview inside the control panel.
  import { onMount, onDestroy } from "svelte";
  import { page } from "$app/state";
  import { listen, emit } from "@tauri-apps/api/event";
  import { playFinishSound, unlockAudio } from "$lib/sounds";
  import { isHostUi, getHostBaseUrl, setConnectionConfig, venueFetch } from "$lib/api_client";
  import { connectTatamiSocket, type TatamiSocket } from "$lib/liveSync";
  import ScoreboardDisplay from "$lib/components/ScoreboardDisplay.svelte";
  import PortalExitButton from "$lib/components/PortalExitButton.svelte";

  // Tatami number from query string, defaults to 1
  let tatamiNumber = $derived(Number(page.url.searchParams.get("tatami") || "1"));
  let isLocalSyncConnected = $state(false);
  let display: ReturnType<typeof ScoreboardDisplay> | undefined = $state();
  let hasLiveState = false;
  let lastBuzzerTs = 0;

  function applyLiveState(data: any) {
    if (!data) return;
    hasLiveState = true;
    isLocalSyncConnected = true;
    display?.apply(data);
  }

  function playEndBuzzer(ts?: number) {
    if (ts && ts === lastBuzzerTs) return;
    if (ts) lastBuzzerTs = ts;
    try {
      playFinishSound();
    } catch {}
  }

  let unlistenSync: (() => void) | null = null;
  let unlistenBuzzer: (() => void) | null = null;
  let tatamiSocket: TatamiSocket | null = null;
  let bc: BroadcastChannel | null = null;
  let destroyed = false;

  onMount(() => {
    unlockAudio();

    // Opened by an operator-tambahan laptop: keep talking to its host.
    const qHost = page.url.searchParams.get("hostUrl");
    if (qHost) {
      setConnectionConfig("client", qHost);
    }

    // Initial HTTP fetch so a freshly opened board shows an ongoing match immediately
    venueFetch(`${getHostBaseUrl()}/api/tatami/${tatamiNumber}/live-state?_t=${Date.now()}`, { cache: "no-store" })
      .then((res) => (res.ok ? res.json() : null))
      .then((json) => {
        if (!destroyed && !hasLiveState && json?.data) {
          applyLiveState(json.data);
        }
      })
      .catch(() => {});

    // On a TV/browser device or an operator-tambahan laptop, live state arrives from
    // the host over WebSocket (the host's own windows get it over Tauri IPC instead).
    if (!isHostUi()) {
      tatamiSocket = connectTatamiSocket(
        "scoring-board",
        tatamiNumber,
        (msg) => {
          if (msg?.type === "tatami_live_state") {
            const data = msg.payload || msg.data;
            if (data && Number(data.tatami) === tatamiNumber) applyLiveState(data);
          } else if (msg?.type === "manual_buzzer" && Number(msg.tatami) === tatamiNumber) {
            playEndBuzzer(Number(msg.timestamp) || undefined);
          }
        },
        // Ask the control panel for its current state so a freshly opened or
        // reconnected scoreboard is not blank until the next change.
        (sock) => {
          isLocalSyncConnected = true;
          sock.send({ type: "request_tatami_state", tatami: tatamiNumber });
        },
        () => {
          isLocalSyncConnected = false;
        },
        // A TV on Wi-Fi can lose the link without a close event: re-ask after 20 s of
        // silence and reconnect if the host does not answer.
        { staleMs: 20000, onStale: (sock) => sock.send({ type: "request_tatami_state", tatami: tatamiNumber }) }
      );
    }
    async function setupIpc() {
      try {
        const uSync = await listen("tatami_live_state", (event: any) => {
          if (event.payload && Number(event.payload.tatami) === tatamiNumber) {
            applyLiveState(event.payload);
          }
        });
        if (destroyed) {
          uSync();
          return;
        }
        unlistenSync = uSync;
        // The main laptop's own window: listening is being connected, also before the first bout.
        if (isHostUi()) isLocalSyncConnected = true;

        const uBuzzer = await listen("tatami_manual_buzzer", (event: any) => {
          if (event.payload && Number(event.payload.tatami) === tatamiNumber) {
            playEndBuzzer(Number(event.payload.timestamp) || undefined);
          }
        });
        if (destroyed) {
          uBuzzer();
          return;
        }
        unlistenBuzzer = uBuzzer;

        await emit("request_tatami_state", { tatami: tatamiNumber });
      } catch (err) {
        console.warn("Tauri IPC listen failed, using HTTP/WS fallback:", err);
      }
    }
    setupIpc();

    if (typeof BroadcastChannel !== "undefined") {
      bc = new BroadcastChannel("ambrilindo_live_sync");
      bc.onmessage = (event) => {
        const d = event.data;
        if (!d || typeof d !== "object") return;
        if (d.type === "manual_buzzer") {
          if (Number(d.tatami) === tatamiNumber) {
            playEndBuzzer(Number(d.timestamp) || undefined);
          }
          return;
        }
        if (d.type === undefined || d.type === "tatami_live_state") {
          const payload = d.type === "tatami_live_state" ? (d.payload || d.data) : d;
          if (payload && Number(payload.tatami) === tatamiNumber) {
            applyLiveState(payload);
          }
        }
      };
    }
  });

  onDestroy(() => {
    destroyed = true;
    if (unlistenSync) unlistenSync();
    if (unlistenBuzzer) unlistenBuzzer();
    tatamiSocket?.close();
    bc?.close();
  });
</script>

<div class="sb-page">
  <ScoreboardDisplay bind:this={display} tatami={tatamiNumber} connected={isLocalSyncConnected} />
</div>
<PortalExitButton title={t("Keluar dari scoreboard?")} autohide />

<style>
  .sb-page {
    width: 100vw;
    height: 100vh;
    height: 100dvh;
    overflow: hidden;
    background-color: #000;
  }
</style>
