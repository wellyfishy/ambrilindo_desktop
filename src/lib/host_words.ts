import { language } from "./i18n.svelte";

/**
 * The Rust side and the licence server answer in Indonesian, also to other laptops, so their
 * messages are translated where they are shown. `{}` stands for what differs. A message that is
 * not in the list is shown as it came. `hostWords.test.ts` checks that license.rs still says them.
 */
export const LICENSE_RS: [id: string, en: string][] = [
  ["Format token lisensi tidak valid.", "The licence format is not valid."],
  ["Token lisensi rusak.", "The licence file is damaged."],
  ["Tanda tangan lisensi rusak.", "The licence signature is damaged."],
  ["Tanda tangan lisensi tidak sah.", "The licence signature is not genuine."],
  ["Isi lisensi tidak dikenali.", "The licence cannot be read."],
  ["Lisensi ini diaktivasi untuk komputer lain. Aktivasi ulang di komputer ini.", "This licence was activated for another computer. Activate it again on this one."],
  ["Jam komputer mundur dari pemakaian terakhir. Perbaiki tanggal/jam komputer; lisensi aktif lagi dengan sendirinya.", "The computer clock is behind the last time the app was used. Correct the date and time; the licence then works again by itself."],
  ["Masa berlaku lisensi sudah habis. Hubungi Ambrilindo untuk perpanjangan, lalu klik Perbarui.", "The licence has expired. Contact Ambrilindo to renew it, then press Refresh."],
  ["Tidak bisa terhubung ke server lisensi. Periksa koneksi internet lalu coba lagi.", "Cannot reach the licence server. Check the internet connection and try again."],
  ["Balasan server lisensi tidak dikenali (HTTP {}).", "The licence server gave an unknown answer (HTTP {})."],
  ["Lisensi belum siap.", "The licence is not ready yet."],
  ["Token dari server tidak cocok dengan komputer ini.", "The licence from the server does not match this computer."],
  ["Masukkan key lisensi.", "Enter the licence code."],
  ["Aktivasi gagal.", "Activation failed."],
  ["Lisensi tidak berlaku.", "The licence is not valid."],
  ["Server menolak pelepasan lisensi (HTTP {}).", "The server refused to release the licence (HTTP {})."],
  ["Gagal menyimpan lisensi: {}", "The licence could not be saved: {}"],
];

/** `backend/views/license_api.py` in ambrilindo_web. */
const LICENSE_SERVER: [id: string, en: string][] = [
  ["Format data tidak valid.", "The data format is not valid."],
  ["Key lisensi dan ID perangkat wajib diisi.", "The licence code is not complete."],
  ["Lisensi ini sudah dicabut. Hubungi Ambrilindo.", "This licence has been withdrawn. Contact Ambrilindo."],
  ["Lisensi sudah expired sejak {}. Hubungi Ambrilindo untuk perpanjangan.", "The licence expired on {}. Contact Ambrilindo to renew it."],
  ["Server lisensi belum dikonfigurasi.", "The licence server is not available right now. Contact Ambrilindo."],
  ["Terlalu banyak percobaan. Coba lagi sebentar.", "Too many attempts. Wait a moment and try again."],
  ["Key lisensi tidak ditemukan.", "This licence code was not found."],
  ["Komputer ini tidak lagi terdaftar pada lisensi tersebut.", "This computer is no longer registered on that licence."],
  [
    "Key ini sudah dipakai di {} dari {} komputer. Lepas lisensi dari komputer lain atau hubungi Ambrilindo.",
    "This licence is already used on {} of {} computers. Release it from another computer or contact Ambrilindo.",
  ],
];

const EVENTS: [id: string, en: string][] = [
  ["Gagal menambahkan event: {}", "The event could not be added: {}"],
  ["Room tidak dapat dimulai — Port {} sedang digunakan oleh aplikasi lain ({})", "Could not start: port {} is used by another program ({})"],
];

const escape = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
const patterns = [...LICENSE_RS, ...LICENSE_SERVER, ...EVENTS].map(([id, en]) => ({
  find: new RegExp(`^${id.split("{}").map(escape).join("(.+)")}$`, "s"),
  en,
}));

export function hostWords(message: string): string {
  if (language() !== "en") return message;
  for (const { find, en } of patterns) {
    const m = message.match(find);
    if (!m) continue;
    let i = 0;
    return en.replace(/\{\}/g, () => m[++i]);
  }
  return message;
}
