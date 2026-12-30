import { t } from "$lib/i18n.svelte";

/**
 * Questions and messages of a match window, in place of the browser's own `confirm` and `alert`.
 * They behave the same: one at a time, Enter answers yes, Esc answers no, and the code that asked
 * waits for the answer. `AskHost.svelte` shows them. Unlike the browser's boxes the page keeps
 * running meanwhile (clock, tablets), so whoever asks has to check its facts again afterwards,
 * and window key handlers have to stop while `isAsking()`.
 */
export interface Question {
  title: string;
  /** Lines below the title, only what the operator needs to decide. */
  lines: string[];
  yes: string;
  /** Without it there is only one button: a message. */
  no?: string;
  danger?: boolean;
}

interface Waiting extends Question {
  id: number;
  answer: (yes: boolean) => void;
}

let queue = $state.raw<Waiting[]>([]);
let nextId = 1;

/** The question on the screen. */
export const asked = () => queue[0] ?? null;
export const isAsking = () => queue.length > 0;

export function ask(question: Question): Promise<boolean> {
  return new Promise((resolve) => {
    const id = nextId++;
    const answer = (yes: boolean) => {
      queue = queue.filter((q) => q.id !== id);
      resolve(yes);
    };
    queue = [...queue, { ...question, id, answer }];
  });
}

export async function tell(title: string, ...lines: string[]): Promise<void> {
  await ask({ title, lines, yes: t("Mengerti") });
}

/** The window is closing: nobody can answer any more. */
export function dropQuestions(): void {
  for (const q of queue) q.answer(false);
}
