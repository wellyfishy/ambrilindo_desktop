/**
 * Bundled static WebP logos of official Indonesian Karate Perguruan (25 PB FORKI members + FORKI).
 * Stored in `static/img/perguruan/*.webp` so they work offline across Tauri desktop, LAN clients,
 * Scoreboard, and Edge PDF export without copying files into `tournament_data/media/`.
 */

export interface PerguruanLogoItem {
  slug: string;
  name: string;
  fullName: string;
  path: string;
  aliases: string[];
}

export const PERGURUAN_LOGOS: PerguruanLogoItem[] = [
  {
    slug: "forki",
    name: "FORKI",
    fullName: "Federasi Olahraga Karate-Do Indonesia",
    path: "/img/perguruan/forki.webp",
    aliases: ["pb forki", "federasi", "karate indonesia"],
  },
  {
    slug: "aski",
    name: "ASKI",
    fullName: "Akademi Seni-Beladiri Karate Indonesia",
    path: "/img/perguruan/aski.webp",
    aliases: ["amura", "amura karate-do indonesia"],
  },
  {
    slug: "bkc",
    name: "BKC",
    fullName: "Bandung Karate Club",
    path: "/img/perguruan/bkc.webp",
    aliases: ["bandung karate club"],
  },
  {
    slug: "black_panther",
    name: "BLACK PANTHER",
    fullName: "International Black Panther Karate Indonesia",
    path: "/img/perguruan/black_panther.webp",
    aliases: ["ibpki", "black panther karate"],
  },
  {
    slug: "budokai",
    name: "BUDOKAI",
    fullName: "Budo Kyokai Karate Indonesia",
    path: "/img/perguruan/budokai.webp",
    aliases: ["pordibya", "budo kyokai"],
  },
  {
    slug: "funakoshi",
    name: "FUNAKOSHI",
    fullName: "Funakoshi Karate-Do Indonesia",
    path: "/img/perguruan/funakoshi.webp",
    aliases: ["goshin jutsu", "gichin funakoshi"],
  },
  {
    slug: "gabdika",
    name: "GABDIKA",
    fullName: "Gabdika Shitoryu Indonesia",
    path: "/img/perguruan/gabdika.webp",
    aliases: ["shitoryu", "shitoryukai", "gabungan beladiri"],
  },
  {
    slug: "goju_ass",
    name: "GOJU ASS",
    fullName: "Goju Ryu Karate-Do Association Indonesia",
    path: "/img/perguruan/goju_ass.webp",
    aliases: ["gojuryu ass", "goju ryu association", "goju-ass"],
  },
  {
    slug: "gojukai",
    name: "GOJUKAI",
    fullName: "Gojuryu Karate-Do Indonesia",
    path: "/img/perguruan/gojukai.webp",
    aliases: ["ikga", "goju ryu"],
  },
  {
    slug: "gokasi",
    name: "GOKASI",
    fullName: "Gojuryu Karate-Do Shinbukan Seluruh Indonesia",
    path: "/img/perguruan/gokasi.webp",
    aliases: ["shinbukan"],
  },
  {
    slug: "inkado",
    name: "INKADO",
    fullName: "Indonesia Karate-Do",
    path: "/img/perguruan/inkado.webp",
    aliases: ["indonesia karate-do"],
  },
  {
    slug: "inkai",
    name: "INKAI",
    fullName: "Institut Karate-Do Indonesia",
    path: "/img/perguruan/inkai.webp",
    aliases: ["institut karate-do indonesia"],
  },
  {
    slug: "inkanas",
    name: "INKANAS",
    fullName: "Institut Karate-Do Nasional",
    path: "/img/perguruan/inkanas.webp",
    aliases: ["institut karate-do nasional"],
  },
  {
    slug: "kala_hitam",
    name: "KALA HITAM",
    fullName: "Perguruan Karate Kala Hitam",
    path: "/img/perguruan/kala_hitam.webp",
    aliases: ["kalahitam"],
  },
  {
    slug: "kei_shin_kan",
    name: "KEI SHIN KAN",
    fullName: "Kei Shin Kan Karate-Do Indonesia",
    path: "/img/perguruan/kei_shin_kan.webp",
    aliases: ["keishinkan"],
  },
  {
    slug: "kki",
    name: "KKI",
    fullName: "Kushin Ryu M. Karate-Do Indonesia",
    path: "/img/perguruan/kki.webp",
    aliases: ["kushin ryu", "kushinryu"],
  },
  {
    slug: "kknsi",
    name: "KKNSI",
    fullName: "Kesatuan Karate-Do Naga Sakti Indonesia",
    path: "/img/perguruan/kknsi.webp",
    aliases: ["naga sakti"],
  },
  {
    slug: "kyokushinkai",
    name: "PMK KYOKUSHINKAI",
    fullName: "Pembinaan Mental Karate Kyokushinkai Indonesia",
    path: "/img/perguruan/kyokushinkai.webp",
    aliases: ["kyokushin", "pmk"],
  },
  {
    slug: "lemkari",
    name: "LEMKARI",
    fullName: "Lembaga Karate-Do Indonesia",
    path: "/img/perguruan/lemkari.webp",
    aliases: ["lembaga karate-do indonesia"],
  },
  {
    slug: "porbikawa",
    name: "PORBIKAWA",
    fullName: "Perguruan Olahraga Beladiri Karate-Do Wayan",
    path: "/img/perguruan/porbikawa.webp",
    aliases: ["wayan"],
  },
  {
    slug: "shindoka",
    name: "SHINDOKA",
    fullName: "Shito-Ryu Indonesia Karate-Do",
    path: "/img/perguruan/shindoka.webp",
    aliases: ["shito-ryu", "shitoryu"],
  },
  {
    slug: "shi_roi_te",
    name: "SHI ROI TE",
    fullName: "Shiroite Karate-Do Indonesia",
    path: "/img/perguruan/shi_roi_te.webp",
    aliases: ["shiroite"],
  },
  {
    slug: "shokaido",
    name: "SHOKAIDO",
    fullName: "Shotokan Kandaga Indonesia",
    path: "/img/perguruan/shokaido.webp",
    aliases: ["kandaga prana", "kandaga"],
  },
  {
    slug: "shotokai",
    name: "SHOTOKAI",
    fullName: "Shotokai Indonesia",
    path: "/img/perguruan/shotokai.webp",
    aliases: ["shoto-kai"],
  },
  {
    slug: "tako",
    name: "TAKO INDONESIA",
    fullName: "Karate-Do TAKO Indonesia",
    path: "/img/perguruan/tako.webp",
    aliases: ["tako"],
  },
  {
    slug: "wadokai",
    name: "WADOKAI",
    fullName: "Wadoryu Karate-Do Indonesia",
    path: "/img/perguruan/wadokai.webp",
    aliases: ["wadoryu", "wado-ryu"],
  },
];

/** Returns true if a stored logo path is a direct browser/static asset URL (no media_dir lookup needed). */
export function isDirectLogoUrl(path: string | null | undefined): boolean {
  if (!path) return false;
  return (
    path.startsWith("http://") ||
    path.startsWith("https://") ||
    path.startsWith("data:") ||
    path.startsWith("/img/")
  );
}
