import { resolveMediaLogos } from "./media_helper";

/** Pictures by their path in the database, each shown as soon as it is there. */
export function mediaLogos() {
  const urls = $state<Record<string, string>>({});

  return {
    url: (path: string | null | undefined): string | undefined => (path ? urls[path] : undefined),
    load(paths: Iterable<string | null | undefined>) {
      for (const path of new Set(paths)) {
        if (!path || urls[path]) continue;
        void resolveMediaLogos([path]).then((all) => {
          if (all[path]) urls[path] = all[path];
        });
      }
    },
  };
}
