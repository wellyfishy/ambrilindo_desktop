// The tick of `ticker.ts`. A file of its own: the window's content policy only runs scripts of the app itself.
let id: ReturnType<typeof setInterval> | undefined;
onmessage = (e: MessageEvent<number>) => {
  clearInterval(id);
  if (e.data > 0) id = setInterval(() => postMessage(0), e.data);
};
