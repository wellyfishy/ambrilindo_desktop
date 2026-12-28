<script lang="ts">
  // Shows the questions of ask.svelte.ts, above every other layer of the match window. It does not
  // move: the operator asks and answers in the middle of a bout.
  import { onDestroy } from "svelte";
  import { modal } from "$lib/modal";
  import { asked, dropQuestions } from "$lib/ask.svelte";

  onDestroy(dropQuestions);
  const q = $derived(asked());
</script>

{#if q}
  {#key q.id}
    <div class="fixed inset-0 z-[300] flex items-center justify-center bg-black/75 p-4 select-none" role="presentation">
      <div
        use:modal={{ onescape: () => q.answer(false) }}
        role="alertdialog"
        aria-modal="true"
        aria-labelledby="ask-title"
        aria-describedby="ask-lines"
        onkeydowncapture={(e) => {
          // Enter still held down from the button that asked is not an answer.
          if (e.repeat && (e.key === "Enter" || e.key === " ")) e.preventDefault();
        }}
        class="w-full max-w-md max-h-full overflow-y-auto bg-[#181a20] border border-white/[0.14] rounded-2xl shadow-2xl p-6 text-zinc-200"
      >
        <h2 id="ask-title" class="text-lg font-black text-white tracking-tight break-words">{q.title}</h2>
        <div id="ask-lines">
          {#each q.lines as line, i (i)}
            <p class="mt-3 text-sm leading-relaxed text-zinc-200 break-words select-text">{line}</p>
          {/each}
        </div>
        <div class="mt-6 flex justify-end gap-2">
          {#if q.no}
            <button
              type="button"
              onclick={() => q.answer(false)}
              class="h-11 px-4 bg-white/[0.04] text-zinc-200 border border-white/[0.1] hover:bg-white/[0.08] hover:text-white font-semibold text-sm rounded-xl transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/60"
            >
              {q.no}
            </button>
          {/if}
          <!-- data-cancel: the cursor starts here, so Enter says yes, as in the browser's own box -->
          <button
            type="button"
            data-cancel
            onclick={() => q.answer(true)}
            class="h-11 px-5 font-bold text-sm rounded-xl transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/70 focus-visible:ring-offset-2 focus-visible:ring-offset-[#181a20] {q.danger
              ? 'bg-rose-600 hover:bg-rose-500 text-white'
              : 'bg-white hover:bg-zinc-200 text-black'}"
          >
            {q.yes}
          </button>
        </div>
      </div>
    </div>
  {/key}
{/if}
