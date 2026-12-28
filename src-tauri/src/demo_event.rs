//! Generator untuk membuat Event Demo lengkap dengan semua kasus nomor tanding,
//! logo perguruan Indonesia (WebP statis), kontingen, perguruan, tatami, wasit,
//! kop surat, berita acara, serta (pada preset "ready") bagan, contoh hasil,
//! repechage, BOB, jadwal 3 hari, dan penugasan tim tatami. Semua kelompok usia ada, dan
//! banyak atlet merangkap: kata, kumite, kata beregu, dan kumite beregu.

use std::collections::HashMap;
use serde::{Deserialize, Serialize};

use crate::db::DatabaseManager;
use crate::models::{
    AssignWasitTatamiInput, BeritaAcaraConfig, CreateBobBaganInput, Event, FestivalRosterState,
    ResultsBookletSignatory, SaveMatchInput, SaveTimetableCellInput, SaveTimetableDayInput,
    SaveTimetablePayload, SaveTimetableRowInput,
};

pub const DEFAULT_DEMO_EVENT_NAME: &str = "KEJUARAAN KARATE DEMO AMBRILINDO 2026";
pub const FORKI_LOGO_PATH: &str = "/img/perguruan/forki.webp";

/// 25 perguruan karate resmi anggota PB FORKI beserta path aset WebP statisnya.
pub const PERGURUAN_CATALOG: &[(&str, &str)] = &[
    ("ASKI", "/img/perguruan/aski.webp"),
    ("BKC", "/img/perguruan/bkc.webp"),
    ("BLACK PANTHER", "/img/perguruan/black_panther.webp"),
    ("BUDOKAI", "/img/perguruan/budokai.webp"),
    ("FUNAKOSHI", "/img/perguruan/funakoshi.webp"),
    ("GABDIKA", "/img/perguruan/gabdika.webp"),
    ("GOJU ASS", "/img/perguruan/goju_ass.webp"),
    ("GOJUKAI", "/img/perguruan/gojukai.webp"),
    ("GOKASI", "/img/perguruan/gokasi.webp"),
    ("INKADO", "/img/perguruan/inkado.webp"),
    ("INKAI", "/img/perguruan/inkai.webp"),
    ("INKANAS", "/img/perguruan/inkanas.webp"),
    ("KALA HITAM", "/img/perguruan/kala_hitam.webp"),
    ("KEI SHIN KAN", "/img/perguruan/kei_shin_kan.webp"),
    ("KKI", "/img/perguruan/kki.webp"),
    ("KKNSI", "/img/perguruan/kknsi.webp"),
    ("PMK KYOKUSHINKAI", "/img/perguruan/kyokushinkai.webp"),
    ("LEMKARI", "/img/perguruan/lemkari.webp"),
    ("PORBIKAWA", "/img/perguruan/porbikawa.webp"),
    ("SHINDOKA", "/img/perguruan/shindoka.webp"),
    ("SHI ROI TE", "/img/perguruan/shi_roi_te.webp"),
    ("SHOKAIDO", "/img/perguruan/shokaido.webp"),
    ("SHOTOKAI", "/img/perguruan/shotokai.webp"),
    ("TAKO INDONESIA", "/img/perguruan/tako.webp"),
    ("WADOKAI", "/img/perguruan/wadokai.webp"),
];

/// 25 kontingen aktif Indonesia (dipasangkan 1:1 dengan 25 logo perguruan WebP)
/// + 1 kontingen kosong untuk pengujian hapus aman & rekap 0.
const DEMO_CONTINGENTS: &[(&str, usize)] = &[
    ("KOTA SAMARINDA", 10),         // INKAI
    ("KOTA BALIKPAPAN", 11),        // INKANAS
    ("KAB. KUTAI KARTANEGARA", 17), // LEMKARI
    ("KOTA BONTANG", 24),           // WADOKAI
    ("DKI JAKARTA PUSAT", 0),       // ASKI
    ("KOTA BANDUNG", 1),            // BKC
    ("KOTA MAKASSAR", 2),           // BLACK PANTHER
    ("DKI JAKARTA BARAT", 3),       // BUDOKAI
    ("KOTA SURABAYA", 4),           // FUNAKOSHI
    ("KOTA SEMARANG", 5),           // GABDIKA
    ("KOTA YOGYAKARTA", 6),         // GOJU ASS
    ("KOTA MEDAN", 7),              // GOJUKAI
    ("KOTA PALEMBANG", 8),          // GOKASI
    ("KOTA DENPASAR", 9),           // INKADO
    ("KOTA PONTIANAK", 12),         // KALA HITAM
    ("KOTA BANJARMASIN", 13),       // KEI SHIN KAN
    ("KOTA MALANG", 14),            // KKI
    ("KOTA MANADO", 15),            // KKNSI
    ("KOTA SOLO", 16),              // PMK KYOKUSHINKAI
    ("KAB. PASER", 18),             // PORBIKAWA
    ("KAB. KUTAI TIMUR", 19),       // SHINDOKA
    ("KAB. PENAJAM PASER UTARA", 20), // SHI ROI TE
    ("KOTA TARAKAN", 21),           // SHOKAIDO
    ("KOTA PADANG", 22),            // SHOTOKAI
    ("KOTA PEKANBARU", 23),         // TAKO INDONESIA
];

const EMPTY_CONTINGENT_NAME: &str = "KAB. BERAU (TANPA ATLET)";
const EMPTY_PERGURUAN_NAME: &str = "PERGURUAN UJI (TANPA ATLET)";

/// (nama, lisensi, perguruan_idx, kab_kota, is_active, keterangan)
const DEMO_WASITS: &[(&str, &str, Option<usize>, &str, bool, Option<&str>)] = &[
    ("SENSEI ANDI PRASETYO", "Wasit WKF / AKF", Some(10), "Kota Samarinda", true, Some("CHIEF REFEREE")),
    ("SENSEI BAMBANG SUTRISNO", "Wasit WKF / AKF", Some(11), "Kota Balikpapan", true, Some("TATAMI MANAGER")),
    ("SENSEI CAHYO NUGROHO", "Wasit Nasional A", Some(17), "Kab. Kutai Kartanegara", true, Some("TATAMI MANAGER")),
    ("SENSEI DEWI KARTIKA", "Wasit Nasional A", Some(24), "Kota Bontang", true, Some("TATAMI MANAGER")),
    ("SENSEI EKO WAHYUDI", "Wasit Nasional A", Some(1), "Kota Bandung", true, Some("TATAMI MANAGER")),
    ("SENSEI FITRI HANDAYANI", "Wasit Nasional A", Some(7), "Kota Medan", true, None),
    ("SENSEI GUNAWAN SALIM", "Wasit Nasional A", Some(14), "Kota Malang", true, None),
    ("SENSEI HENDRA WIJAYA", "Wasit Nasional B", Some(0), "DKI Jakarta Pusat", true, None),
    ("SENSEI INDAH PERMATA", "Wasit Nasional B", Some(5), "Kota Semarang", true, None),
    ("SENSEI JOKO SANTOSO", "Wasit Nasional B", Some(9), "Kota Denpasar", true, None),
    ("SENSEI KURNIAWAN HADI", "Wasit Nasional B", Some(19), "Kab. Kutai Timur", true, None),
    ("SENSEI LINDA MARLINA", "Juri Nasional A", Some(21), "Kota Tarakan", true, None),
    ("SENSEI MUHAMMAD RIDWAN", "Juri Nasional A", Some(23), "Kota Pekanbaru", true, None),
    ("SENSEI NURUL HIDAYAH", "Juri Nasional A", Some(18), "Kab. Paser", true, None),
    ("SENSEI OKTAVIANUS LALU", "Juri Nasional A", Some(15), "Kota Manado", true, None),
    ("SENSEI PRAMONO ADJI", "Juri Nasional B", Some(8), "Kota Palembang", true, None),
    ("SENSEI QORIAH RAHMAWATI", "Juri Nasional B", Some(6), "Kota Yogyakarta", true, None),
    ("SENSEI RAHMAT HIDAYAT", "Juri Nasional B", Some(12), "Kota Pontianak", true, None),
    ("SENSEI SURYA DHARMA", "Juri Nasional B", Some(13), "Kota Banjarmasin", true, None),
    ("SENSEI TRI WAHYUNINGSIH", "Juri Nasional B", Some(20), "Kab. Penajam Paser Utara", true, None),
    ("SENSEI UMAR BAKRI", "Wasit Daerah", Some(22), "Kota Padang", true, None),
    ("SENSEI VINA KUSUMA", "Wasit Daerah", Some(4), "Kota Surabaya", true, None),
    ("SENSEI WAHYUDI SAPUTRA", "Juri Daerah", Some(2), "Kota Makassar", true, None),
    ("SENSEI YUNI HARIANI", "Juri Daerah", Some(3), "DKI Jakarta Barat", true, None),
    ("SENSEI ZAINAL ABIDIN", "Juri Daerah", Some(16), "Kota Solo", true, None),
    ("SENSEI ARIF BUDIMAN", "Juri Daerah", None, "Kota Balikpapan", true, None),
    ("SENSEI DEDI SETIAWAN", "Juri Daerah", Some(10), "Kota Samarinda", false, Some("NON-AKTIF UJI")),
    ("SENSEI RINA MELATI", "Wasit Daerah", Some(11), "Kota Balikpapan", false, Some("NON-AKTIF UJI")),
];

const FIRST_PUTRA: &[&str] = &[
    "ARYA", "BIMA", "CANDRA", "DIMAS", "FAJAR", "GILANG", "HAFIZ", "ILHAM", "JOKO", "KEVIN",
    "LUTFI", "MALIK", "NAUFAL", "OKI", "PANDU", "RAFLI", "SATRIA", "TAUFIK", "UMAR", "VINO",
    "WAHYU", "YOGA", "ZIDAN", "ALDI", "BAYU", "DAFA", "ERLANGGA", "FARHAN", "GALIH", "HENDRA",
    "IHSAN", "JOVAN", "KRESNA", "LUKMAN", "MAULANA", "NANDA", "OSCAR", "PRATAMA", "QAISAR", "RIZKY",
];

const FIRST_PUTRI: &[&str] = &[
    "AISYAH", "BUNGA", "CITRA", "DINDA", "ELSA", "FATIMAH", "GITA", "HANA", "INTAN", "JIHAN",
    "KAYLA", "LAILA", "MUTIARA", "NABILA", "OLIVIA", "PUTRI", "QONITA", "RANIA", "SALWA", "TIARA",
    "ULYA", "VINA", "WINDA", "YASMIN", "ZAHRA", "ADELIA", "BILQIS", "CLARISA", "DEWI", "ERIKA",
    "FEBRINA", "GRACE", "HUSNA", "INDIRA", "JESSICA", "KARINA", "LARAS", "MELISA", "NADIA", "OKTAVIA",
];

const FAMILY_NAMES: &[&str] = &[
    "PRATAMA", "SAPUTRA", "WIJAYA", "HIDAYAT", "KURNIAWAN", "SANTOSO", "RAMADHAN", "NUGROHO",
    "LESTARI", "MAHARANI", "PERMATA", "ANGGRAINI", "RAHMAWATI", "SETIAWAN", "UTAMI", "KUSUMA",
    "MAULANA", "HAKIM", "PERDANA", "SIREGAR", "NASUTION", "HARAHAP", "PUTRA", "DEWI",
    "WIBOWO", "SUSANTO", "GUNAWAN", "HARTONO", "SUBAGIO", "PRIBADI",
];

const KATA_DEMO_NAMES: &[&str] = &[
    "BASSAI DAI", "KANKU DAI", "EMPI", "JION", "GOJUSHIHO SHO", "UNSU",
    "KURURUNFA", "SEIPAI", "PAPUREN", "CHATANYARA KUSHANKU", "SUPARINPEI", "ANNAN",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DemoEventPreset {
    Ready,
    Raw,
}

impl DemoEventPreset {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "" | "ready" | "siap_pakai" | "lengkap" => Ok(Self::Ready),
            "raw" | "data_mentah" | "mentah" => Ok(Self::Raw),
            other => Err(format!("Preset demo event tidak dikenal: '{}'. Gunakan 'ready' atau 'raw'.", other)),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Raw => "raw",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateDemoEventResult {
    pub event: Event,
    pub preset: String,
    pub categories: usize,
    /// Entries: someone in both kata and kumite counts twice.
    pub athletes: usize,
    /// Different people, team members included.
    pub people: usize,
    pub contingents: usize,
    pub perguruans: usize,
    pub wasits: usize,
    pub bagans: usize,
    pub finished_matches: usize,
    pub timetable_days: usize,
}

#[derive(Clone, Copy)]
enum ReadyAction {
    Undrawn,
    DrawOnly,
    DrawAndFinish,
    DrawAndFinishWithRepechageReady,
    DrawAndFinishWithRepechageDone,
    RoundRobinAndFinish,
}

struct TournamentCatSpec {
    key: &'static str,
    name: &'static str,
    count: usize,
    has_vr: bool,
    seeds: usize,
    same_contingent: Option<(usize, usize)>, // (count_of_first_athletes, contingent_idx)
    last_no_perguruan: bool,
    ready_action: ReadyAction,
}

struct TeamCatSpec {
    key: &'static str,
    name: &'static str,
    teams: usize,
    members: usize,
    has_vr: bool,
}

struct FestivalCatSpec {
    key: &'static str,
    name: &'static str,
    count: usize,
    pattern: Option<&'static [Option<usize>]>,
    ready_action: ReadyAction,
}

const FEST_PAT_6_CLASH_FREE: &[Option<usize>] = &[Some(0), Some(0), Some(0), Some(1), Some(2), Some(3)];
const FEST_PAT_10_CLASH: &[Option<usize>] = &[
    Some(0), Some(0), Some(0), Some(0), Some(0), Some(0), Some(1), Some(2), Some(3), Some(1),
];
const FEST_PAT_4_NO_CONTINGENT: &[Option<usize>] = &[None, None, Some(1), Some(2)];

const fn category(key: &'static str, name: &'static str, count: usize, has_vr: bool, seeds: usize, ready_action: ReadyAction) -> TournamentCatSpec {
    TournamentCatSpec { key, name, count, has_vr, seeds, same_contingent: None, last_no_perguruan: false, ready_action }
}

const fn team(key: &'static str, name: &'static str, teams: usize, members: usize, has_vr: bool) -> TeamCatSpec {
    TeamCatSpec { key, name, teams, members, has_vr }
}

const TOURNAMENT_SPECS: &[TournamentCatSpec] = &[
    // Every age group, in order. 17 to 32 athletes are drawn as 2 pools, more than 32 as 4.
    category("pud_kata_pa", "TOURNAMENT PRA USIA DINI - KATA PERORANGAN PUTRA", 8, false, 0, ReadyAction::DrawAndFinish),
    category("pud_kata_pi", "TOURNAMENT PRA USIA DINI - KATA PERORANGAN PUTRI", 6, false, 0, ReadyAction::DrawOnly),
    category("pud_kumite_pa", "TOURNAMENT PRA USIA DINI - KUMITE -20 KG PUTRA", 6, false, 0, ReadyAction::DrawOnly),
    category("pud_kumite_pi", "TOURNAMENT PRA USIA DINI - KUMITE -20 KG PUTRI", 4, false, 0, ReadyAction::DrawOnly),
    category("ud_kata_pa", "TOURNAMENT USIA DINI - KATA PERORANGAN PUTRA", 16, false, 2, ReadyAction::DrawOnly),
    category("ud_kata_pi", "TOURNAMENT USIA DINI - KATA PERORANGAN PUTRI", 12, false, 2, ReadyAction::DrawAndFinish),
    category("ud_kumite_25_pa", "TOURNAMENT USIA DINI - KUMITE -25 KG PUTRA", 12, false, 0, ReadyAction::DrawOnly),
    category("ud_kumite_30_pa", "TOURNAMENT USIA DINI - KUMITE -30 KG PUTRA", 8, false, 0, ReadyAction::DrawOnly),
    category("ud_kumite_25_pi", "TOURNAMENT USIA DINI - KUMITE -25 KG PUTRI", 8, false, 0, ReadyAction::DrawOnly),
    category("pp_kata_pa", "TOURNAMENT PRA PEMULA - KATA PERORANGAN PUTRA", 24, false, 2, ReadyAction::DrawOnly),
    category("pp_kata_pi", "TOURNAMENT PRA PEMULA - KATA PERORANGAN PUTRI", 18, false, 2, ReadyAction::DrawOnly),
    category("pp_kumite_30_pa", "TOURNAMENT PRA PEMULA - KUMITE -30 KG PUTRA", 16, false, 2, ReadyAction::DrawOnly),
    category("pp_kumite_35_pa", "TOURNAMENT PRA PEMULA - KUMITE -35 KG PUTRA", 14, false, 2, ReadyAction::DrawOnly),
    category("pp_kumite_30_pi", "TOURNAMENT PRA PEMULA - KUMITE -30 KG PUTRI", 10, false, 0, ReadyAction::DrawOnly),
    category("p_kata_pa", "TOURNAMENT PEMULA - KATA PERORANGAN PUTRA", 34, false, 4, ReadyAction::DrawOnly),
    category("p_kata_pi", "TOURNAMENT PEMULA - KATA PERORANGAN PUTRI", 16, false, 2, ReadyAction::DrawOnly),
    category("p_kumite_40_pa", "TOURNAMENT PEMULA - KUMITE -40 KG PUTRA", 22, false, 2, ReadyAction::DrawOnly),
    category("p_kumite_45_pa", "TOURNAMENT PEMULA - KUMITE -45 KG PUTRA", 12, false, 2, ReadyAction::DrawOnly),
    category("p_kumite_35_pi", "TOURNAMENT PEMULA - KUMITE -35 KG PUTRI", 12, false, 2, ReadyAction::DrawOnly),
    category("k_kumite_57_pa", "TOURNAMENT KADET - KUMITE -57 KG PUTRA", 12, true, 2, ReadyAction::DrawOnly),
    category("k_kumite_47_pi", "TOURNAMENT KADET - KUMITE -47 KG PUTRI", 18, true, 2, ReadyAction::DrawOnly),
    category("j_kumite_53_pi", "TOURNAMENT JUNIOR - KUMITE -53 KG PUTRI", 8, true, 2, ReadyAction::DrawOnly),
    category("u21_kata_pa", "TOURNAMENT UNDER 21 - KATA PERORANGAN PUTRA", 8, false, 2, ReadyAction::DrawOnly),
    category("u21_kata_pi", "TOURNAMENT UNDER 21 - KATA PERORANGAN PUTRI", 6, false, 0, ReadyAction::DrawOnly),
    category("u21_kumite_75_pa", "TOURNAMENT UNDER 21 - KUMITE -75 KG PUTRA", 10, true, 2, ReadyAction::DrawOnly),
    category("s_kumite_84_pa", "TOURNAMENT SENIOR - KUMITE -84 KG PUTRA", 6, true, 0, ReadyAction::DrawOnly),
    category("s_kumite_61_pi", "TOURNAMENT SENIOR - KUMITE -61 KG PUTRI", 8, true, 2, ReadyAction::DrawOnly),
    // Special cases: empty, one, two, round robin, BYE, same contingent, referchange, pools.
    TournamentCatSpec {
        key: "t_empty",
        name: "TOURNAMENT KADET - KATA PERORANGAN PUTRI",
        count: 0,
        has_vr: false,
        seeds: 0,
        same_contingent: None,
        last_no_perguruan: false,
        ready_action: ReadyAction::Undrawn,
    },
    TournamentCatSpec {
        key: "t_solo",
        name: "TOURNAMENT SENIOR - KATA PERORANGAN PUTRA",
        count: 1,
        has_vr: false,
        seeds: 0,
        same_contingent: None,
        last_no_perguruan: false,
        ready_action: ReadyAction::DrawAndFinish,
    },
    TournamentCatSpec {
        key: "t_2_kata_pi",
        name: "TOURNAMENT SENIOR - KATA PERORANGAN PUTRI",
        count: 2,
        has_vr: false,
        seeds: 0,
        same_contingent: None,
        last_no_perguruan: false,
        ready_action: ReadyAction::DrawAndFinish,
    },
    TournamentCatSpec {
        key: "t_3_rr_kumite",
        name: "TOURNAMENT SENIOR - KUMITE -55 KG PUTRA",
        count: 3,
        has_vr: true,
        seeds: 0,
        same_contingent: None,
        last_no_perguruan: false,
        ready_action: ReadyAction::RoundRobinAndFinish,
    },
    TournamentCatSpec {
        key: "t_3_undrawn",
        name: "TOURNAMENT JUNIOR - KATA PERORANGAN PUTRI",
        count: 3,
        has_vr: false,
        seeds: 0,
        same_contingent: None,
        last_no_perguruan: false,
        ready_action: ReadyAction::Undrawn,
    },
    TournamentCatSpec {
        key: "t_4_kumite_pi",
        name: "TOURNAMENT SENIOR - KUMITE -50 KG PUTRI",
        count: 4,
        has_vr: true,
        seeds: 0,
        same_contingent: None,
        last_no_perguruan: false,
        ready_action: ReadyAction::DrawAndFinish,
    },
    TournamentCatSpec {
        key: "t_4_kumite_60",
        name: "TOURNAMENT SENIOR - KUMITE -60 KG PUTRA",
        count: 4,
        has_vr: true,
        seeds: 0,
        same_contingent: None,
        last_no_perguruan: false,
        ready_action: ReadyAction::DrawAndFinish,
    },
    TournamentCatSpec {
        key: "t_5_bye",
        name: "TOURNAMENT JUNIOR - KUMITE -60 KG PUTRA",
        count: 5,
        has_vr: true,
        seeds: 0,
        same_contingent: Some((2, 0)),
        last_no_perguruan: false,
        ready_action: ReadyAction::DrawOnly,
    },
    TournamentCatSpec {
        key: "t_8_rep_vr",
        name: "TOURNAMENT SENIOR - KUMITE -67 KG PUTRA",
        count: 8,
        has_vr: true,
        seeds: 2,
        same_contingent: Some((3, 1)),
        last_no_perguruan: false,
        ready_action: ReadyAction::DrawAndFinishWithRepechageReady,
    },
    TournamentCatSpec {
        key: "t_8_rep_done",
        name: "TOURNAMENT JUNIOR - KATA PERORANGAN PUTRA",
        count: 8,
        has_vr: false,
        seeds: 2,
        same_contingent: Some((2, 2)),
        last_no_perguruan: false,
        ready_action: ReadyAction::DrawAndFinishWithRepechageDone,
    },
    TournamentCatSpec {
        key: "t_8_kumite_75",
        name: "TOURNAMENT SENIOR - KUMITE -75 KG PUTRA",
        count: 8,
        has_vr: true,
        seeds: 2,
        same_contingent: None,
        last_no_perguruan: false,
        ready_action: ReadyAction::DrawAndFinish,
    },
    TournamentCatSpec {
        key: "t_9_undrawn",
        name: "TOURNAMENT JUNIOR - KUMITE -67 KG PUTRA",
        count: 9,
        has_vr: true,
        seeds: 2,
        same_contingent: Some((2, 0)),
        last_no_perguruan: true,
        ready_action: ReadyAction::Undrawn,
    },
    TournamentCatSpec {
        key: "t_12_u21",
        name: "TOURNAMENT UNDER 21 - KUMITE -61 KG PUTRI",
        count: 12,
        has_vr: true,
        seeds: 2,
        same_contingent: None,
        last_no_perguruan: false,
        ready_action: ReadyAction::DrawOnly,
    },
    TournamentCatSpec {
        key: "t_16_full",
        name: "TOURNAMENT KADET - KUMITE -52 KG PUTRA",
        count: 16,
        has_vr: true,
        seeds: 4,
        same_contingent: None,
        last_no_perguruan: false,
        ready_action: ReadyAction::DrawOnly,
    },
    TournamentCatSpec {
        key: "t_20_2pool",
        name: "TOURNAMENT KADET - KATA PERORANGAN PUTRA",
        count: 20,
        has_vr: false,
        seeds: 2,
        same_contingent: None,
        last_no_perguruan: false,
        ready_action: ReadyAction::DrawOnly,
    },
    TournamentCatSpec {
        key: "t_36_4pool",
        name: "TOURNAMENT JUNIOR - KUMITE -55 KG PUTRA",
        count: 36,
        has_vr: true,
        seeds: 4,
        same_contingent: None,
        last_no_perguruan: false,
        ready_action: ReadyAction::DrawOnly,
    },
];

const TEAM_SPECS: &[TeamCatSpec] = &[
    team("p_team_kata_pa", "TOURNAMENT PEMULA - KATA BEREGU PUTRA", 5, 3, false),
    team("k_team_kata_pi", "TOURNAMENT KADET - KATA BEREGU PUTRI", 4, 3, false),
    team("j_team_kata_pa", "TOURNAMENT JUNIOR - KATA BEREGU PUTRA", 6, 3, false),
    team("s_team_kata_pa", "TOURNAMENT SENIOR - KATA BEREGU PUTRA", 4, 3, false),
    team("k_team_kumite_pi", "TOURNAMENT KADET - KUMITE BEREGU PUTRI", 4, 3, true),
    team("j_team_kumite_pa", "TOURNAMENT JUNIOR - KUMITE BEREGU PUTRA", 6, 5, true),
    TeamCatSpec {
        key: "team_kata_pi",
        name: "TOURNAMENT SENIOR - KATA BEREGU PUTRI",
        teams: 3,
        members: 3,
        has_vr: false,
    },
    TeamCatSpec {
        key: "team_kumite_pa",
        name: "TOURNAMENT SENIOR - KUMITE BEREGU PUTRA",
        teams: 4,
        members: 5,
        has_vr: true,
    },
    TeamCatSpec {
        key: "team_kumite_pi",
        name: "TOURNAMENT SENIOR - KUMITE BEREGU PUTRI",
        teams: 2,
        members: 3,
        has_vr: true,
    },
];

const FESTIVAL_SPECS: &[FestivalCatSpec] = &[
    // 1-5 groups + edge counts (drawn in preset "ready")
    FestivalCatSpec {
        key: "f_1g_done",
        name: "FESTIVAL USIA DINI - KATA PERORANGAN PUTRA",
        count: 4,
        pattern: None,
        ready_action: ReadyAction::DrawAndFinish,
    },
    FestivalCatSpec {
        key: "f_2g",
        name: "FESTIVAL PRA PEMULA - KATA PERORANGAN PUTRI",
        count: 8,
        pattern: None,
        ready_action: ReadyAction::DrawOnly,
    },
    FestivalCatSpec {
        key: "f_3g",
        name: "FESTIVAL PEMULA - KATA PERORANGAN PUTRA",
        count: 12,
        pattern: None,
        ready_action: ReadyAction::DrawOnly,
    },
    FestivalCatSpec {
        key: "f_4g",
        name: "FESTIVAL PRA PEMULA - KUMITE -35 KG PUTRA",
        count: 16,
        pattern: None,
        ready_action: ReadyAction::DrawOnly,
    },
    FestivalCatSpec {
        key: "f_5g",
        name: "FESTIVAL USIA DINI - KUMITE -30 KG PUTRA",
        count: 20,
        pattern: None,
        ready_action: ReadyAction::DrawOnly,
    },
    FestivalCatSpec {
        key: "f_2_atlet",
        name: "FESTIVAL PRA PEMULA - KATA PERORANGAN PUTRA",
        count: 2,
        pattern: None,
        ready_action: ReadyAction::DrawOnly,
    },
    FestivalCatSpec {
        key: "f_5_bye",
        name: "FESTIVAL USIA DINI - KUMITE -25 KG PUTRI",
        count: 5,
        pattern: None,
        ready_action: ReadyAction::DrawOnly,
    },
    // Anti-collision, no-contingent & Auto-Mix / Smart-Mix cases (left undrawn in "ready")
    FestivalCatSpec {
        key: "f_6_clash_free",
        name: "FESTIVAL USIA DINI - KATA PERORANGAN PUTRI",
        count: 6,
        pattern: Some(FEST_PAT_6_CLASH_FREE),
        ready_action: ReadyAction::Undrawn,
    },
    FestivalCatSpec {
        key: "f_10_clash",
        name: "FESTIVAL PRA USIA DINI - KATA PERORANGAN PUTRA",
        count: 10,
        pattern: Some(FEST_PAT_10_CLASH),
        ready_action: ReadyAction::Undrawn,
    },
    FestivalCatSpec {
        key: "f_4_no_cont",
        name: "FESTIVAL PRA PEMULA - KUMITE -30 KG PUTRI",
        count: 4,
        pattern: Some(FEST_PAT_4_NO_CONTINGENT),
        ready_action: ReadyAction::Undrawn,
    },
    FestivalCatSpec {
        key: "f_mix_solo_30",
        name: "FESTIVAL PEMULA - KUMITE -30 KG PUTRA",
        count: 1,
        pattern: None,
        ready_action: ReadyAction::Undrawn,
    },
    FestivalCatSpec {
        key: "f_mix_target_35",
        name: "FESTIVAL PEMULA - KUMITE -35 KG PUTRA",
        count: 3,
        pattern: None,
        ready_action: ReadyAction::Undrawn,
    },
    FestivalCatSpec {
        key: "f_mix_comp_m20",
        name: "FESTIVAL PRA USIA DINI - KUMITE -20 KG PUTRA",
        count: 1,
        pattern: None,
        ready_action: ReadyAction::Undrawn,
    },
    FestivalCatSpec {
        key: "f_mix_comp_p20",
        name: "FESTIVAL PRA USIA DINI - KUMITE +20 KG PUTRA",
        count: 1,
        pattern: None,
        ready_action: ReadyAction::Undrawn,
    },
    FestivalCatSpec {
        key: "f_mix_tri_ud20",
        name: "FESTIVAL USIA DINI - KUMITE -20 KG PUTRA",
        count: 1,
        pattern: None,
        ready_action: ReadyAction::Undrawn,
    },
    FestivalCatSpec {
        key: "f_mix_age_kata",
        name: "FESTIVAL PRA USIA DINI - KATA PERORANGAN PUTRI",
        count: 1,
        pattern: None,
        ready_action: ReadyAction::Undrawn,
    },
    FestivalCatSpec {
        key: "f_solo_nomatch_wt",
        name: "FESTIVAL USIA DINI - KUMITE -45 KG PUTRA",
        count: 1,
        pattern: None,
        ready_action: ReadyAction::Undrawn,
    },
    FestivalCatSpec {
        key: "f_solo_nomatch_age",
        name: "FESTIVAL KADET - KATA PERORANGAN PUTRI",
        count: 1,
        pattern: None,
        ready_action: ReadyAction::Undrawn,
    },
];

struct NameGen {
    idx_putra: usize,
    idx_putri: usize,
}

impl NameGen {
    fn new() -> Self {
        Self {
            idx_putra: 0,
            idx_putri: 0,
        }
    }

    fn next(&mut self, is_putri: bool) -> String {
        let (pool, counter) = if is_putri {
            (FIRST_PUTRI, &mut self.idx_putri)
        } else {
            (FIRST_PUTRA, &mut self.idx_putra)
        };
        let k = *counter;
        *counter += 1;
        let first = pool[k % pool.len()];
        let cycle = k / pool.len();
        let fam = FAMILY_NAMES[(cycle * 7 + k) % FAMILY_NAMES.len()];
        if cycle >= FAMILY_NAMES.len() {
            format!("{} {} {}", first, fam, cycle + 1)
        } else {
            format!("{} {}", first, fam)
        }
    }
}

/// Age group and gender: "PEMULA PUTRA" for "TOURNAMENT PEMULA - KATA PERORANGAN PUTRA".
fn group_of(cat_name: &str) -> String {
    let age = cat_name.split(" - ").next().unwrap_or("").split_once(' ').map_or("", |(_, age)| age);
    format!("{} {}", age, if is_putri_name(cat_name) { "PUTRI" } else { "PUTRA" })
}

/// Someone who competes: one name and contingent, with an entry (`backend_atlet`) per category.
struct Person {
    name: String,
    contingent: usize,
    has_perguruan: bool,
    kata: bool,
    kumite: bool,
}

/// Everybody of the tournament categories, per age group and gender.
#[derive(Default)]
struct People {
    groups: HashMap<String, Vec<Person>>,
    turn: usize,
}

impl People {
    /// Contingents take turns; the first eight send more athletes, so they can also fill teams.
    fn next_contingent(&mut self) -> usize {
        let n = DEMO_CONTINGENTS.len();
        let k = self.turn % (n + 8);
        self.turn += 1;
        if k < n { k } else { k - n }
    }

    /// The line-up of one individual category. Three out of five kata athletes also compete in
    /// kumite, so the kumite categories have to come first.
    fn line_up(&mut self, spec: &TournamentCatSpec, names: &mut NameGen) -> Vec<(String, usize, bool)> {
        let kata = is_kata_cat(spec.name);
        let group = group_of(spec.name);
        let mut out: Vec<(String, usize, bool)> = Vec::with_capacity(spec.count);
        for i in 0..spec.count {
            let fixed = spec.same_contingent.filter(|&(n, _)| i < n).map(|(_, u)| u);
            if kata && i % 5 < 3 {
                let free = |p: &Person| !p.kata && p.has_perguruan && fixed.is_none_or(|u| p.contingent == u);
                let people = self.groups.entry(group.clone()).or_default();
                let pick = people
                    .iter()
                    .position(|p| free(p) && !out.iter().any(|o| o.1 == p.contingent))
                    .or_else(|| people.iter().position(free));
                if let Some(at) = pick {
                    people[at].kata = true;
                    out.push((people[at].name.clone(), people[at].contingent, true));
                    continue;
                }
            }
            let contingent = fixed.unwrap_or_else(|| self.next_contingent());
            let has_perguruan = !(spec.last_no_perguruan && i + 1 == spec.count);
            let name = names.next(is_putri_name(spec.name));
            out.push((name.clone(), contingent, has_perguruan));
            self.groups.entry(group.clone()).or_default().push(Person { name, contingent, has_perguruan, kata, kumite: !kata });
        }
        out
    }

    /// The teams of one category: contingent and members. The contingents with the most athletes of
    /// that age send a team, those who do both kata and kumite first; reserves fill it up.
    fn teams(&mut self, spec: &TeamCatSpec, names: &mut NameGen) -> Vec<(usize, Vec<String>)> {
        let people = self.groups.entry(group_of(spec.name)).or_default();
        let size = |u: usize, people: &[Person]| {
            let of = people.iter().filter(|p| p.contingent == u);
            (of.clone().any(|p| p.kata && p.kumite), of.count())
        };
        let mut order: Vec<usize> = (0..DEMO_CONTINGENTS.len()).collect();
        order.sort_by_key(|&u| std::cmp::Reverse(size(u, people)));
        order
            .into_iter()
            .take(spec.teams)
            .map(|u| {
                let mut own: Vec<&Person> = people.iter().filter(|p| p.contingent == u).collect();
                own.sort_by_key(|p| !(p.kata && p.kumite));
                let mut members: Vec<String> = own.into_iter().take(spec.members).map(|p| p.name.clone()).collect();
                while members.len() < spec.members {
                    let name = names.next(is_putri_name(spec.name));
                    members.push(name.clone());
                    people.push(Person { name, contingent: u, has_perguruan: true, kata: false, kumite: false });
                }
                (u, members)
            })
            .collect()
    }

    fn count(&self) -> usize {
        self.groups.values().map(Vec::len).sum()
    }
}

fn is_putri_name(cat_name: &str) -> bool {
    cat_name.to_ascii_uppercase().contains("PUTRI")
}

fn is_kata_cat(cat_name: &str) -> bool {
    cat_name
        .to_ascii_uppercase()
        .split(|c: char| !c.is_alphanumeric())
        .any(|w| w == "KATA")
}

/// Generates a unique event code for demo events when user leaves kode_event empty.
fn generate_demo_code() -> String {
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let salt: u16 = rand::random();
    format!("DEMO{:06X}{:02X}", (millis & 0xFFFFFF) as u32, (salt & 0xFF) as u8)
}

impl DatabaseManager {
    /// Creates a comprehensive Demo Event with all Indonesian perguruan logos (static WebP),
    /// all tournament & festival category edge cases, contingents, tatamis, referees,
    /// kop surat, berita acara, and (for `DemoEventPreset::Ready`) pre-drawn brackets,
    /// realistic completed results, repechage, BOB, 3-day timetable, and tatami referee teams.
    pub async fn create_demo_event(
        &self,
        nama_event: Option<String>,
        kode_event: Option<String>,
        preset: DemoEventPreset,
    ) -> Result<CreateDemoEventResult, String> {
        let pool = self.get_pool()?;

        let final_name = nama_event
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(DEFAULT_DEMO_EVENT_NAME)
            .to_string();

        let final_code = match kode_event.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(c) => c.to_ascii_uppercase(),
            None => generate_demo_code(),
        };

        let mut names = NameGen::new();
        let mut people = People::default();
        let mut festival_people: usize = 0;
        let mut cat_ids: HashMap<&'static str, i64> = HashMap::new();
        let mut tatami_ids: Vec<i64> = Vec::with_capacity(4);
        let mut wasit_ids: Vec<i64> = Vec::with_capacity(DEMO_WASITS.len());
        let mut athlete_entries_count: usize = 0;

        // Phase 1: Insert Event + Master Data + Categories + Athletes inside one BEGIN IMMEDIATE transaction.
        let event_id = {
            let mut tx = pool
                .begin_with("BEGIN IMMEDIATE")
                .await
                .map_err(|e| format!("Gagal memulai transaksi demo event: {}", e))?;

            let ev_id = sqlx::query(
                "INSERT INTO backend_event (nama_event, kode_event, is_live_sync_enabled) VALUES (?, ?, 0)",
            )
            .bind(&final_name)
            .bind(&final_code)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("Gagal membuat event demo: {}", e))?
            .last_insert_rowid();

            // 1. 25 Indonesian Perguruan + 1 empty perguruan
            let mut perguruan_ids: Vec<i64> = Vec::with_capacity(PERGURUAN_CATALOG.len() + 1);
            for &(p_name, _) in PERGURUAN_CATALOG {
                let pid = sqlx::query("INSERT INTO backend_perguruan (nama_perguruan, event_id) VALUES (?, ?)")
                    .bind(p_name)
                    .bind(ev_id)
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| format!("Gagal membuat perguruan {}: {}", p_name, e))?
                    .last_insert_rowid();
                perguruan_ids.push(pid);
            }
            let _empty_p_id = sqlx::query("INSERT INTO backend_perguruan (nama_perguruan, event_id) VALUES (?, ?)")
                .bind(EMPTY_PERGURUAN_NAME)
                .bind(ev_id)
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("Gagal membuat perguruan kosong: {}", e))?
                .last_insert_rowid();

            // 2. 25 active contingents (each linked to a distinct perguruan static WebP logo) + 1 empty contingent
            let mut utusan_ids: Vec<i64> = Vec::with_capacity(DEMO_CONTINGENTS.len() + 1);
            let mut utusan_perguruan: Vec<usize> = Vec::with_capacity(DEMO_CONTINGENTS.len());
            for &(u_name, p_idx) in DEMO_CONTINGENTS {
                let logo_path = PERGURUAN_CATALOG[p_idx].1;
                let uid = sqlx::query("INSERT INTO backend_utusan (nama_utusan, event_id, logo) VALUES (?, ?, ?)")
                    .bind(u_name)
                    .bind(ev_id)
                    .bind(logo_path)
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| format!("Gagal membuat kontingen {}: {}", u_name, e))?
                    .last_insert_rowid();
                utusan_ids.push(uid);
                utusan_perguruan.push(p_idx);
            }
            sqlx::query("INSERT INTO backend_utusan (nama_utusan, event_id, logo) VALUES (?, ?, ?)")
                .bind(EMPTY_CONTINGENT_NAME)
                .bind(ev_id)
                .bind(FORKI_LOGO_PATH)
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("Gagal membuat kontingen kosong: {}", e))?;

            // 3. 4 Tatamis
            for t_num in 1..=4i32 {
                let tid = sqlx::query(
                    "INSERT INTO backend_tatami (tatami_number, event_id, detail_bagan_id) VALUES (?, ?, NULL)",
                )
                .bind(t_num)
                .bind(ev_id)
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("Gagal membuat tatami {}: {}", t_num, e))?
                .last_insert_rowid();
                tatami_ids.push(tid);
            }

            // 4. 28 Wasit & Juri
            for (idx, &(w_name, lisensi, p_idx, kab_kota, is_active, ket)) in DEMO_WASITS.iter().enumerate() {
                let no_lis = format!("LIS-DEMO-{:03}", idx + 1);
                let p_id = p_idx.map(|i| perguruan_ids[i]);
                let wid = sqlx::query(
                    "INSERT INTO backend_wasit (nama_wasit, lisensi, no_lisensi, is_active, created_at, event_id, perguruan_id, kab_kota, foto, keterangan)
                     VALUES (?, ?, ?, ?, strftime('%Y-%m-%d %H:%M:%f', 'now'), ?, ?, ?, NULL, ?)",
                )
                .bind(w_name)
                .bind(lisensi)
                .bind(&no_lis)
                .bind(if is_active { 1 } else { 0 })
                .bind(ev_id)
                .bind(p_id)
                .bind(kab_kota)
                .bind(ket)
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("Gagal membuat wasit {}: {}", w_name, e))?
                .last_insert_rowid();
                wasit_ids.push(wid);
            }

            // 5. Kop Surat (with FORKI WebP logo)
            sqlx::query(
                "INSERT INTO backend_kopsurat (event_id, logo, nama_organisasi, alamat, kontak) VALUES (?, ?, ?, ?, ?)",
            )
            .bind(ev_id)
            .bind(FORKI_LOGO_PATH)
            .bind("PANITIA PELAKSANA KEJUARAAN KARATE DEMO AMBRILINDO")
            .bind("GOR Segiri Samarinda\nJl. Kesuma Bangsa No. 1, Samarinda, Kalimantan Timur")
            .bind("20 - 22 Desember 2026 • demo@ambrilindo.com")
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("Gagal membuat kop surat demo: {}", e))?;

            // 6. Tournament Individual Categories + Athletes
            let mut rot: usize = 0;
            let n_active_u = DEMO_CONTINGENTS.len();

            // Kumite first: the kata categories take part of their athletes from there.
            let mut specs: Vec<&TournamentCatSpec> = TOURNAMENT_SPECS.iter().collect();
            specs.sort_by_key(|s| is_kata_cat(s.name));
            for spec in specs {
                let cid = sqlx::query(
                    "INSERT INTO backend_nomortanding (nama_nomor_tanding, event_id, is_bob, has_vr) VALUES (?, ?, 0, ?)",
                )
                .bind(spec.name)
                .bind(ev_id)
                .bind(if spec.has_vr { 1 } else { 0 })
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("Gagal membuat kategori {}: {}", spec.name, e))?
                .last_insert_rowid();
                cat_ids.insert(spec.key, cid);

                for (i, (athlete_name, u_idx, has_perguruan)) in people.line_up(spec, &mut names).into_iter().enumerate() {
                    let p_id = has_perguruan.then(|| perguruan_ids[utusan_perguruan[u_idx]]);
                    let u_id = Some(utusan_ids[u_idx]);
                    let priority = if i < spec.seeds { 1 } else { 0 };

                    sqlx::query(
                        "INSERT INTO backend_atlet (nama_atlet, event_id, nomor_tanding_id, perguruan_id, utusan_id, nik, kode_atlet, additional_code, is_priority)
                         VALUES (?, ?, ?, ?, ?, NULL, NULL, NULL, ?)",
                    )
                    .bind(&athlete_name)
                    .bind(ev_id)
                    .bind(cid)
                    .bind(p_id)
                    .bind(u_id)
                    .bind(priority)
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| format!("Gagal membuat atlet {}: {}", athlete_name, e))?;
                    athlete_entries_count += 1;
                }
            }

            // 7. Team Categories (Kata Beregu & Kumite Beregu) + Team Captain & MEMBER_* Rows
            let mut team_seq: usize = 0;
            let mut team_labels: std::collections::HashSet<String> = std::collections::HashSet::new();
            for spec in TEAM_SPECS {
                let cid = sqlx::query(
                    "INSERT INTO backend_nomortanding (nama_nomor_tanding, event_id, is_bob, has_vr) VALUES (?, ?, 0, ?)",
                )
                .bind(spec.name)
                .bind(ev_id)
                .bind(if spec.has_vr { 1 } else { 0 })
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("Gagal membuat kategori beregu {}: {}", spec.name, e))?
                .last_insert_rowid();
                cat_ids.insert(spec.key, cid);

                for (u_idx, members) in people.teams(spec, &mut names) {
                    team_seq += 1;
                    let u_id = utusan_ids[u_idx];
                    let p_id = perguruan_ids[utusan_perguruan[u_idx]];
                    let team_code = format!("B_DEMO{}_{}", ev_id, team_seq);
                    // Named after a member whose first name no other team has: clashes go by name.
                    let label_of = |m: &String| format!("TEAM {} CS", m.split_whitespace().next().unwrap_or("TIM"));
                    let team_label = members
                        .iter()
                        .map(label_of)
                        .find(|l| !team_labels.contains(l))
                        .unwrap_or_else(|| format!("TEAM {} CS", members[0]));
                    team_labels.insert(team_label.clone());

                    sqlx::query(
                        "INSERT INTO backend_atlet (nama_atlet, event_id, nomor_tanding_id, perguruan_id, utusan_id, nik, kode_atlet, additional_code, is_priority)
                         VALUES (?, ?, ?, ?, ?, NULL, NULL, ?, 0)",
                    )
                    .bind(&team_label)
                    .bind(ev_id)
                    .bind(cid)
                    .bind(p_id)
                    .bind(u_id)
                    .bind(&team_code)
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| format!("Gagal membuat tim {}: {}", team_label, e))?;
                    athlete_entries_count += 1;

                    for (m_idx, m_name) in members.iter().enumerate() {
                        let m_code = format!("MEMBER_{}_{}", team_code, m_idx + 1);
                        sqlx::query(
                            "INSERT INTO backend_atlet (nama_atlet, event_id, nomor_tanding_id, perguruan_id, utusan_id, nik, kode_atlet, additional_code, is_priority)
                             VALUES (?, ?, ?, ?, ?, NULL, NULL, ?, 0)",
                        )
                        .bind(m_name)
                        .bind(ev_id)
                        .bind(cid)
                        .bind(p_id)
                        .bind(u_id)
                        .bind(&m_code)
                        .execute(&mut *tx)
                        .await
                        .map_err(|e| format!("Gagal membuat anggota tim {}: {}", m_name, e))?;
                    }
                }
            }

            // 8. Festival Categories + Athletes
            for spec in FESTIVAL_SPECS {
                let cid = sqlx::query(
                    "INSERT INTO backend_nomortanding (nama_nomor_tanding, event_id, is_bob, has_vr) VALUES (?, ?, 0, 0)",
                )
                .bind(spec.name)
                .bind(ev_id)
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("Gagal membuat kategori festival {}: {}", spec.name, e))?
                .last_insert_rowid();
                cat_ids.insert(spec.key, cid);

                let putri = is_putri_name(spec.name);
                for i in 0..spec.count {
                    let u_opt = match spec.pattern {
                        Some(pat) => pat.get(i).copied().flatten(),
                        None => {
                            let pick = rot % n_active_u;
                            rot += 1;
                            Some(pick)
                        }
                    };
                    let u_id = u_opt.map(|idx| utusan_ids[idx]);
                    let p_id = Some(perguruan_ids[u_opt.map(|idx| utusan_perguruan[idx]).unwrap_or(rot % PERGURUAN_CATALOG.len())]);
                    let athlete_name = names.next(putri);

                    sqlx::query(
                        "INSERT INTO backend_atlet (nama_atlet, event_id, nomor_tanding_id, perguruan_id, utusan_id, nik, kode_atlet, additional_code, is_priority)
                         VALUES (?, ?, ?, ?, ?, NULL, NULL, NULL, 0)",
                    )
                    .bind(&athlete_name)
                    .bind(ev_id)
                    .bind(cid)
                    .bind(p_id)
                    .bind(u_id)
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| format!("Gagal membuat atlet festival {}: {}", athlete_name, e))?;
                    athlete_entries_count += 1;
                    festival_people += 1;
                }
            }

            tx.commit()
                .await
                .map_err(|e| format!("Gagal commit data master demo event: {}", e))?;

            ev_id
        };

        // 9. Berita Acara configuration (uses existing helper, applies to both Raw and Ready presets)
        self.save_berita_acara_config(BeritaAcaraConfig {
            event_id,
            nomor_surat: format!("001/BA-DEMO/FORKI/XII/2026"),
            tanggal_pengesahan: "22 Desember 2026".to_string(),
            catatan_sanksi: "Seluruh pertandingan simulasi berlangsung tertib sesuai regulasi WKF & PB FORKI."
                .to_string(),
            signatories: vec![
                ResultsBookletSignatory {
                    jabatan: "Ketua Panitia Pelaksana".to_string(),
                    peran: "Penyelenggara".to_string(),
                    nama: "H. B. SANTOSO".to_string(),
                    gelar: Some("S.H., M.H.".to_string()),
                    nomor_lisensi: None,
                    instansi: Some("Panitia Kejuaraan Demo Ambrilindo".to_string()),
                },
                ResultsBookletSignatory {
                    jabatan: "Technical Delegate".to_string(),
                    peran: "Pengawas Teknis".to_string(),
                    nama: "SENSEI BAMBANG SUTRISNO".to_string(),
                    gelar: None,
                    nomor_lisensi: Some("TD-FORKI-2026".to_string()),
                    instansi: Some("PB FORKI".to_string()),
                },
                ResultsBookletSignatory {
                    jabatan: "Chief Referee".to_string(),
                    peran: "Dewan Wasit".to_string(),
                    nama: "SENSEI ANDI PRASETYO".to_string(),
                    gelar: None,
                    nomor_lisensi: Some("WKF-REF-001".to_string()),
                    instansi: Some("Komisi Perwasitan FORKI".to_string()),
                },
            ],
        })
        .await?;

        let mut total_bagans: usize = 0;
        let mut finished_matches: usize = 0;
        let mut timetable_days: usize = 0;

        if preset == DemoEventPreset::Ready {
            // Phase 2A: Draw Tournament Elimination Categories (single, 2-pool, 4-pool, beregu)
            let mut draw_cat_ids: Vec<i64> = Vec::new();
            let mut vr_cat_ids: Vec<i64> = Vec::new();

            for spec in TOURNAMENT_SPECS {
                if !matches!(spec.ready_action, ReadyAction::Undrawn | ReadyAction::RoundRobinAndFinish) {
                    if let Some(&cid) = cat_ids.get(spec.key) {
                        draw_cat_ids.push(cid);
                        if spec.has_vr {
                            vr_cat_ids.push(cid);
                        }
                    }
                }
            }
            for spec in TEAM_SPECS {
                if let Some(&cid) = cat_ids.get(spec.key) {
                    draw_cat_ids.push(cid);
                    if spec.has_vr {
                        vr_cat_ids.push(cid);
                    }
                }
            }

            if !draw_cat_ids.is_empty() {
                let summary = self
                    .execute_drawing_bagan_inner(event_id, draw_cat_ids, "both", vr_cat_ids)
                    .await?;
                total_bagans += summary.bagans_created;
            }

            // Phase 2B: Create Round-Robin bracket for 3-athlete Kumite Senior -55 KG Putra
            let rr_bagan_id = if let Some(&cid) = cat_ids.get("t_3_rr_kumite") {
                let bid = self.create_round_robin_bagan_inner(event_id, cid).await?;
                total_bagans += 1;
                Some(bid)
            } else {
                None
            };

            // Phase 2C: Draw Festival categories (1-5 groups + 2-athlete + 5-athlete odd)
            let mut fest_draw_ids: Vec<i64> = Vec::new();
            for spec in FESTIVAL_SPECS {
                if !matches!(spec.ready_action, ReadyAction::Undrawn) {
                    if let Some(&cid) = cat_ids.get(spec.key) {
                        fest_draw_ids.push(cid);
                    }
                }
            }
            if !fest_draw_ids.is_empty() {
                let fest_summary = self
                    .execute_drawing_festival_bagan_inner(event_id, fest_draw_ids.clone(), "kontingen")
                    .await?;
                total_bagans += fest_summary.bagans_created;

                // Persist festival roster format ("bagan") and tatami distribution
                let mut tatami_assignments: HashMap<String, Vec<i64>> = HashMap::new();
                for (idx, cid) in fest_draw_ids.iter().enumerate() {
                    let t_id = tatami_ids[idx % tatami_ids.len()];
                    tatami_assignments.entry(t_id.to_string()).or_default().push(*cid);
                }
                let _ = self
                    .save_festival_roster_state(
                        event_id,
                        FestivalRosterState {
                            tatami_assignments,
                            athlete_pairings: HashMap::new(),
                            mix_groups: Vec::new(),
                            format: Some("bagan".to_string()),
                            manual_order: None,
                        },
                    )
                    .await;
            }

            // Phase 2D: Play out completed demo categories using save_match_result so advancement,
            // podiums, medal standings, repechage, BOB candidates, and Results Booklet are 100% genuine.
            let mut bob_source_bagan_ids: Vec<i64> = Vec::new();
            let mut bout_seed: usize = 0;

            if let Some(bid) = rr_bagan_id {
                finished_matches += self
                    .play_out_round_robin_bagan(bid, false, true, tatami_ids[0], &mut bout_seed)
                    .await?;
                bob_source_bagan_ids.push(bid);
            }

            for spec in TOURNAMENT_SPECS {
                let should_finish = matches!(
                    spec.ready_action,
                    ReadyAction::DrawAndFinish
                        | ReadyAction::DrawAndFinishWithRepechageReady
                        | ReadyAction::DrawAndFinishWithRepechageDone
                );
                if !should_finish {
                    continue;
                }
                let Some(&cid) = cat_ids.get(spec.key) else { continue };
                let Some(bid) = self.find_main_bagan_id(cid).await? else { continue };
                let is_kata = is_kata_cat(spec.name);
                let tid = tatami_ids[bout_seed % tatami_ids.len()];
                finished_matches += self
                    .play_out_elimination_bagan(bid, is_kata, spec.has_vr, tid, &mut bout_seed)
                    .await?;

                // BOB candidates: Kumite Senior Putra (-60, -67, -75 KG)
                if matches!(spec.key, "t_4_kumite_60" | "t_8_rep_vr" | "t_8_kumite_75") {
                    bob_source_bagan_ids.push(bid);
                }

                // Repechage brackets
                if matches!(
                    spec.ready_action,
                    ReadyAction::DrawAndFinishWithRepechageReady | ReadyAction::DrawAndFinishWithRepechageDone
                ) {
                    let rep = self.generate_repechage_bracket(bid).await?;
                    total_bagans += 1;
                    if matches!(spec.ready_action, ReadyAction::DrawAndFinishWithRepechageDone) {
                        finished_matches += self
                            .play_out_elimination_bagan(rep.repechage_bagan_id, is_kata, spec.has_vr, tid, &mut bout_seed)
                            .await?;
                    }
                }
            }

            // Finish 1 festival category (1 group, 4 athletes) for demo festival results
            if let Some(&cid) = cat_ids.get("f_1g_done") {
                if let Some(bid) = self.find_main_bagan_id(cid).await? {
                    finished_matches += self
                        .play_out_festival_bagan(bid, true, tatami_ids[0], &mut bout_seed)
                        .await?;
                }
            }

            // Phase 2E: Create BOB Kumite Senior Putra bracket from the 4 finished Kumite Senior Putra champions
            if bob_source_bagan_ids.len() >= 2 {
                let bob_res = self
                    .create_bob_bagan_inner(CreateBobBaganInput {
                        event_id,
                        nama_bob: "BEST OF THE BEST KUMITE SENIOR PUTRA".to_string(),
                        source_bagan_ids: bob_source_bagan_ids,
                        shuffle_type: Some("kontingen".to_string()),
                        format_type: Some("elimination".to_string()),
                        tipe_tanding: Some("2".to_string()),
                        has_vr: Some(true),
                    })
                    .await?;
                cat_ids.insert("bob_kumite_pa", bob_res.nomor_tanding_id);
                total_bagans += 1;
            }

            // Phase 2F: Build 3-Day Timetable across 4 Tatamis (leaving some categories in pool for scheduling tests)
            timetable_days = self.seed_demo_timetable(event_id, &tatami_ids, &cat_ids).await?;

            // Phase 2G: Assign referee panels to Tatami 1, 2, and 3 (6 seats each = 18 referees),
            // leaving 8 active referees in reserve pool (for Tatami 4 & auto-assign testing) + 2 inactive.
            let core_seats = ["tatami_manager", "referee", "judge_1", "judge_2", "judge_3", "judge_4"];
            for t_idx in 0..3 {
                let tid = tatami_ids[t_idx];
                for (s_idx, &seat) in core_seats.iter().enumerate() {
                    let w_idx = t_idx * core_seats.len() + s_idx;
                    if let Some(&wid) = wasit_ids.get(w_idx) {
                        self.assign_wasit_tatami(AssignWasitTatamiInput {
                            event_id,
                            tatami_id: tid,
                            wasit_id: wid,
                            posisi: seat.to_string(),
                        })
                        .await?;
                    }
                }
            }
        }

        let categories_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM backend_nomortanding WHERE event_id = ?",
        )
        .bind(event_id)
        .fetch_one(pool)
        .await
        .unwrap_or(cat_ids.len() as i64);

        Ok(CreateDemoEventResult {
            event: Event {
                id: event_id,
                nama_event: Some(final_name),
                kode_event: Some(final_code),
                is_live_sync_enabled: false,
                is_open: false,
            },
            preset: preset.as_str().to_string(),
            categories: categories_count as usize,
            athletes: athlete_entries_count,
            people: people.count() + festival_people,
            contingents: DEMO_CONTINGENTS.len() + 1,
            perguruans: PERGURUAN_CATALOG.len() + 1,
            wasits: DEMO_WASITS.len(),
            bagans: total_bagans,
            finished_matches,
            timetable_days,
        })
    }

    async fn find_main_bagan_id(&self, nomor_tanding_id: i64) -> Result<Option<i64>, String> {
        let pool = self.get_pool()?;
        sqlx::query_scalar(
            "SELECT id FROM backend_bagan WHERE nomor_tanding_id = ? AND COALESCE(bagan_kind, '') != 'repechage' ORDER BY id ASC LIMIT 1",
        )
        .bind(nomor_tanding_id)
        .fetch_optional(pool)
        .await
        .map_err(|e| format!("Gagal mencari bagan kategori {}: {}", nomor_tanding_id, e))
    }

    /// Plays out a single-elimination or repechage bracket round by round using `save_match_result`.
    async fn play_out_elimination_bagan(
        &self,
        bagan_id: i64,
        is_kata: bool,
        has_vr: bool,
        tatami_id: i64,
        seed: &mut usize,
    ) -> Result<usize, String> {
        let pool = self.get_pool()?;
        let mut played = 0usize;

        for round in 1..=4i32 {
            let rows: Vec<(i64, Option<i64>, Option<i64>)> = sqlx::query_as(
                "SELECT id, atlet1_id, atlet2_id FROM backend_detailbagan
                 WHERE bagan_id = ? AND round = ? AND selesai = 0
                 ORDER BY urutan ASC",
            )
            .bind(bagan_id)
            .bind(round)
            .fetch_all(pool)
            .await
            .map_err(|e| format!("Gagal memuat partai demo round {}: {}", round, e))?;

            for (match_id, a1, a2) in rows {
                // Normal bout: both sides populated. Solo 1-athlete final (round 4): one side populated.
                let solo_final = round == 4 && a1.is_some() != a2.is_some();
                if a1.is_none() || a2.is_none() {
                    if !solo_final {
                        continue;
                    }
                }

                let winner = if solo_final {
                    if a1.is_some() { "1" } else { "2" }
                } else if (*seed % 3) == 1 {
                    "2"
                } else {
                    "1"
                };

                let input = build_demo_save_input(match_id, bagan_id, is_kata, has_vr, winner, solo_final, *seed);
                *seed += 1;

                let _ = sqlx::query("UPDATE backend_detailbagan SET assigned_tatami_id = ? WHERE id = ?")
                    .bind(tatami_id)
                    .bind(match_id)
                    .execute(pool)
                    .await;

                self.save_match_result(input).await?;
                played += 1;
            }
        }

        Ok(played)
    }

    /// Plays out all bouts of a round-robin bracket cleanly.
    async fn play_out_round_robin_bagan(
        &self,
        bagan_id: i64,
        is_kata: bool,
        has_vr: bool,
        tatami_id: i64,
        seed: &mut usize,
    ) -> Result<usize, String> {
        let pool = self.get_pool()?;
        let rows: Vec<(i64, Option<i64>, Option<i64>)> = sqlx::query_as(
            "SELECT id, atlet1_id, atlet2_id FROM backend_detailbagan
             WHERE bagan_id = ? AND selesai = 0 AND atlet1_id IS NOT NULL AND atlet2_id IS NOT NULL
             ORDER BY round ASC, urutan ASC",
        )
        .bind(bagan_id)
        .fetch_all(pool)
        .await
        .map_err(|e| format!("Gagal memuat partai round-robin demo: {}", e))?;

        // Give distinct win totals (2 wins, 1 win, 0 wins) so podium is unambiguous without tie-cycles
        let mut played = 0usize;
        for (idx, (match_id, _a1, _a2)) in rows.into_iter().enumerate() {
            let winner = if idx == 2 { "2" } else { "1" };
            let input = build_demo_save_input(match_id, bagan_id, is_kata, has_vr, winner, false, *seed);
            *seed += 1;

            let _ = sqlx::query("UPDATE backend_detailbagan SET assigned_tatami_id = ? WHERE id = ?")
                .bind(tatami_id)
                .bind(match_id)
                .execute(pool)
                .await;

            self.save_match_result(input).await?;
            played += 1;
        }
        Ok(played)
    }

    /// Plays out a festival bracket (round 1 semifinals -> round 2 finals).
    async fn play_out_festival_bagan(
        &self,
        bagan_id: i64,
        is_kata: bool,
        tatami_id: i64,
        seed: &mut usize,
    ) -> Result<usize, String> {
        let pool = self.get_pool()?;
        let mut played = 0usize;

        for round in 1..=2i32 {
            let rows: Vec<(i64, Option<i64>, Option<i64>)> = sqlx::query_as(
                "SELECT id, atlet1_id, atlet2_id FROM backend_detailbagan
                 WHERE bagan_id = ? AND round = ? AND selesai = 0 AND atlet1_id IS NOT NULL AND atlet2_id IS NOT NULL
                 ORDER BY urutan ASC",
            )
            .bind(bagan_id)
            .bind(round)
            .fetch_all(pool)
            .await
            .map_err(|e| format!("Gagal memuat partai festival demo: {}", e))?;

            for (match_id, _, _) in rows {
                let winner = if (*seed % 2) == 0 { "1" } else { "2" };
                let input = build_demo_save_input(match_id, bagan_id, is_kata, false, winner, false, *seed);
                *seed += 1;

                let _ = sqlx::query("UPDATE backend_detailbagan SET assigned_tatami_id = ? WHERE id = ?")
                    .bind(tatami_id)
                    .bind(match_id)
                    .execute(pool)
                    .await;

                self.save_match_result(input).await?;
                played += 1;
            }
        }
        Ok(played)
    }

    /// Seeds a 3-day timetable on 4 tatamis: the youngest on day 1, kadet to senior on day 2, teams
    /// and BOB on day 3. Kata is before the break and kumite after it, so nobody who does both is
    /// due on two tatamis at once. Categories without a bracket stay unscheduled on purpose.
    async fn seed_demo_timetable(
        &self,
        event_id: i64,
        tatami_ids: &[i64],
        cat_ids: &HashMap<&'static str, i64>,
    ) -> Result<usize, String> {
        if tatami_ids.len() < 4 {
            return Ok(0);
        }
        type Item = (&'static str, Option<&'static str>);
        /// Biggest categories first, each on the tatami with the least work; then by age again.
        fn spread(columns: &mut [Vec<Item>; 4], load: &mut [usize; 4], items: Vec<(&'static str, usize)>) {
            let mut sized: Vec<(usize, (&'static str, usize))> = items.into_iter().enumerate().collect();
            sized.sort_by_key(|&(_, (_, bouts))| std::cmp::Reverse(bouts));
            let mut placed: [Vec<(usize, Item)>; 4] = Default::default();
            for (age, (key, bouts)) in sized {
                let t = (0..4).min_by_key(|&t| load[t]).unwrap_or(0);
                load[t] += bouts.max(4);
                placed[t].push((age, (key, None)));
            }
            for (column, mut items) in columns.iter_mut().zip(placed) {
                items.sort_by_key(|&(age, _)| age);
                column.extend(items.into_iter().map(|(_, item)| item));
            }
        }

        let is_young = |name: &str| ["USIA DINI", "PEMULA"].iter().any(|age| name.contains(age));
        let drawn = |young: bool, kata: bool| -> Vec<(&'static str, usize)> {
            let mut specs: Vec<&TournamentCatSpec> = TOURNAMENT_SPECS
                .iter()
                .filter(|s| !matches!(s.ready_action, ReadyAction::Undrawn))
                .filter(|s| is_young(s.name) == young && is_kata_cat(s.name) == kata)
                .filter(|s| !matches!(s.key, "t_20_2pool" | "t_36_4pool"))
                .collect();
            let ages = ["PRA USIA DINI", "USIA DINI", "PRA PEMULA", "PEMULA", "KADET", "JUNIOR", "UNDER 21", "SENIOR"];
            specs.sort_by_key(|s| ages.iter().position(|a| group_of(s.name).starts_with(a)));
            specs.into_iter().map(|s| (s.key, s.count.saturating_sub(1))).collect()
        };
        let teams = |kata: bool| -> Vec<(&'static str, usize)> {
            TEAM_SPECS.iter().filter(|s| is_kata_cat(s.name) == kata).map(|s| (s.key, s.teams)).collect()
        };
        // A category split over two tatamis comes first: both halves start together, then its final.
        let split = |key: &'static str, count: usize| -> ([Vec<Item>; 4], [usize; 4]) {
            (
                [vec![(key, Some("top")), (key, Some("final"))], vec![(key, Some("bottom"))], Vec::new(), Vec::new()],
                [count / 2, count / 2, 0, 0],
            )
        };

        // Day 1 morning: the drawn festival categories, on the tatami of the festival roster, then kata.
        let mut morning: ([Vec<Item>; 4], [usize; 4]) = Default::default();
        let fest = FESTIVAL_SPECS.iter().filter(|s| !matches!(s.ready_action, ReadyAction::Undrawn));
        for (i, spec) in fest.enumerate() {
            morning.0[i % 4].push((spec.key, None));
            morning.1[i % 4] += spec.count;
        }
        spread(&mut morning.0, &mut morning.1, drawn(true, true));
        let mut afternoon: ([Vec<Item>; 4], [usize; 4]) = Default::default();
        spread(&mut afternoon.0, &mut afternoon.1, drawn(true, false));
        let day1 = (morning.0, afternoon.0);

        let mut morning = split("t_20_2pool", 20);
        spread(&mut morning.0, &mut morning.1, drawn(false, true));
        let mut afternoon = split("t_36_4pool", 36);
        spread(&mut afternoon.0, &mut afternoon.1, drawn(false, false));
        let day2 = (morning.0, afternoon.0);

        let mut morning: ([Vec<Item>; 4], [usize; 4]) = Default::default();
        spread(&mut morning.0, &mut morning.1, teams(true));
        let mut afternoon: ([Vec<Item>; 4], [usize; 4]) = Default::default();
        spread(&mut afternoon.0, &mut afternoon.1, teams(false));
        // The champions may also be in their contingent's team: BOB follows on that tatami.
        if let Some(column) = afternoon.0.iter_mut().find(|c| c.iter().any(|i| i.0 == "team_kumite_pa")) {
            column.push(("bob_kumite_pa", None));
        }
        let day3 = (morning.0, afternoon.0);

        let label = |time: &str, text: &str| SaveTimetableRowInput {
            id: None,
            order: 0,
            row_type: "label".to_string(),
            time_label: time.to_string(),
            label_text: text.to_string(),
            cells: Vec::new(),
        };
        let slots = |columns: &[Vec<Item>; 4]| -> Vec<SaveTimetableRowInput> {
            (0..columns.iter().map(Vec::len).max().unwrap_or(0))
                .map(|r| SaveTimetableRowInput {
                    id: None,
                    order: 0,
                    row_type: "slot".to_string(),
                    time_label: String::new(),
                    label_text: String::new(),
                    cells: (0..4)
                        .map(|t| {
                            let item = columns[t].get(r);
                            SaveTimetableCellInput {
                                tatami_id: tatami_ids[t],
                                nomor_tanding_id: item.and_then(|i| cat_ids.get(i.0).copied()),
                                custom_text: String::new(),
                                part: item.and_then(|i| i.1).map(str::to_string),
                            }
                        })
                        .collect(),
                })
                .collect()
        };

        // The day starts at 08:30 in the Jadwal page.
        let plan = [
            ("2026-12-20", "UPACARA PEMBUKAAN & BRIEFING WASIT", day1),
            ("2026-12-21", "CHECK-IN ATLET & TIMBANG BADAN", day2),
            ("2026-12-22", "CHECK-IN TIM BEREGU", day3),
        ];
        let mut days = Vec::with_capacity(plan.len());
        for (date, opening, (morning, afternoon)) in plan {
            let day = self.add_timetable_day(event_id).await?;
            let mut rows = vec![label("08:30 - 09:00", opening)];
            rows.extend(slots(&morning));
            rows.push(label("12:00 - 13:00", "ISTIRAHAT / ISHOMA"));
            rows.extend(slots(&afternoon));
            if date == "2026-12-22" {
                rows.push(label("16:00 - 17:00", "UPP & PENUTUPAN KEJUARAAN"));
            }
            for (i, row) in rows.iter_mut().enumerate() {
                row.order = i as i32;
            }
            days.push(SaveTimetableDayInput { day_id: day.id, tanggal: Some(date.to_string()), rows });
        }
        let count = days.len();

        self.save_timetable_data(event_id, SaveTimetablePayload { days }).await?;
        Ok(count)
    }
}

fn build_demo_save_input(
    match_id: i64,
    bagan_id: i64,
    is_kata: bool,
    has_vr: bool,
    winner: &str,
    solo_final: bool,
    seed: usize,
) -> SaveMatchInput {
    if solo_final {
        let (s1, s2) = if winner == "1" { ("24.4", "0") } else { ("0", "24.4") };
        return SaveMatchInput {
            match_id,
            bagan_id,
            score1: Some(s1.to_string()),
            score2: Some(s2.to_string()),
            scorekecil1: None,
            scorekecil2: None,
            pemenang: Some(winner.to_string()),
            kata1: if is_kata && winner == "1" { Some("UNSU".to_string()) } else { None },
            kata2: if is_kata && winner == "2" { Some("UNSU".to_string()) } else { None },
            vr1: has_vr,
            vr2: has_vr,
            hantei: false,
            selesai: true,
            juri_scores1: if is_kata && winner == "1" {
                Some(r#"["8.2","8.1","8.1","8.2","8.0"]"#.to_string())
            } else {
                None
            },
            juri_scores2: if is_kata && winner == "2" {
                Some(r#"["8.2","8.1","8.1","8.2","8.0"]"#.to_string())
            } else {
                None
            },
            senshu: None,
            penalties1: None,
            penalties2: None,
            win_reason: Some("normal".to_string()),
            techniques1: None,
            techniques2: None,
        };
    }

    if is_kata {
        let kata_aka = KATA_DEMO_NAMES[seed % KATA_DEMO_NAMES.len()].to_string();
        let kata_ao = KATA_DEMO_NAMES[(seed + 3) % KATA_DEMO_NAMES.len()].to_string();
        let high_total = "24.6";
        let low_total = "23.8";
        let high_juri = r#"["8.3","8.2","8.2","8.1","8.3"]"#;
        let low_juri = r#"["7.9","8.0","7.9","8.0","7.8"]"#;
        let (s1, s2, j1, j2) = if winner == "1" {
            (high_total, low_total, high_juri, low_juri)
        } else {
            (low_total, high_total, low_juri, high_juri)
        };
        SaveMatchInput {
            match_id,
            bagan_id,
            score1: Some(s1.to_string()),
            score2: Some(s2.to_string()),
            scorekecil1: None,
            scorekecil2: None,
            pemenang: Some(winner.to_string()),
            kata1: Some(kata_aka),
            kata2: Some(kata_ao),
            vr1: false,
            vr2: false,
            hantei: false,
            selesai: true,
            juri_scores1: Some(j1.to_string()),
            juri_scores2: Some(j2.to_string()),
            senshu: None,
            penalties1: None,
            penalties2: None,
            win_reason: Some("normal".to_string()),
            techniques1: None,
            techniques2: None,
        }
    } else {
        // Varied realistic WKF Kumite outcomes: normal, senshu tie, 8-point gap, hantei
        let (s1, s2, senshu, hantei, reason) = match seed % 4 {
            0 => {
                if winner == "1" {
                    ("5", "2", Some("1"), false, "normal")
                } else {
                    ("2", "5", Some("2"), false, "normal")
                }
            }
            1 => ("3", "3", Some(winner), false, "senshu"),
            2 => {
                if winner == "1" {
                    ("8", "0", Some("1"), false, "8_point")
                } else {
                    ("0", "8", Some("2"), false, "8_point")
                }
            }
            _ => ("2", "2", None, true, "hantei"),
        };

        SaveMatchInput {
            match_id,
            bagan_id,
            score1: Some(s1.to_string()),
            score2: Some(s2.to_string()),
            scorekecil1: None,
            scorekecil2: None,
            pemenang: Some(winner.to_string()),
            kata1: None,
            kata2: None,
            vr1: has_vr,
            vr2: has_vr,
            hantei,
            selesai: true,
            juri_scores1: None,
            juri_scores2: None,
            senshu: senshu.map(|s| s.to_string()),
            penalties1: Some(r#"{"c1":false,"c2":false,"c3":false,"hc":false,"h":false}"#.to_string()),
            penalties2: Some(r#"{"c1":true,"c2":false,"c3":false,"hc":false,"h":false}"#.to_string()),
            win_reason: Some(reason.to_string()),
            techniques1: None,
            techniques2: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::real_db_copy;

    #[tokio::test]
    async fn demo_event_raw_preset_creates_all_cases_without_bagans() {
        let Some(t) = real_db_copy().await else { return };
        let res = t
            .db
            .create_demo_event(
                Some("EVENT DEMO MENTAH TEST".to_string()),
                Some("DEMO-RAW-01".to_string()),
                DemoEventPreset::Raw,
            )
            .await
            .expect("raw demo event");

        assert_eq!(res.preset, "raw");
        assert_eq!(res.event.kode_event.as_deref(), Some("DEMO-RAW-01"));
        assert_eq!(res.perguruans, PERGURUAN_CATALOG.len() + 1);
        assert_eq!(res.contingents, DEMO_CONTINGENTS.len() + 1);
        assert_eq!(res.wasits, DEMO_WASITS.len());
        assert_eq!(res.bagans, 0);
        assert_eq!(res.finished_matches, 0);
        assert_eq!(res.timetable_days, 0);
        assert!(res.categories >= TOURNAMENT_SPECS.len() + TEAM_SPECS.len() + FESTIVAL_SPECS.len());

        // Every contingent must have a static WebP logo path under /img/perguruan/
        let contingents = t.db.get_enriched_contingents(res.event.id).await.unwrap();
        assert_eq!(contingents.len(), DEMO_CONTINGENTS.len() + 1);
        for c in &contingents {
            let logo = c.logo.as_deref().unwrap_or("");
            assert!(
                logo.starts_with("/img/perguruan/") && logo.ends_with(".webp"),
                "contingent {:?} has unexpected logo {:?}",
                c.nama_utusan,
                c.logo
            );
        }

        // Kop surat & Berita acara must exist
        let kop = t.db.get_kop_surat(res.event.id).await.unwrap().expect("kop surat");
        assert_eq!(kop.logo.as_deref(), Some(FORKI_LOGO_PATH));
        let ba = t.db.get_berita_acara_config(res.event.id).await.unwrap();
        assert!(!ba.nomor_surat.is_empty());
        assert_eq!(ba.signatories.len(), 3);

        // Jadwal and the printed roster know which festival categories each tatami plays, and a
        // mixed group keeps the names parents and coaches look for.
        let roster = t.db.get_festival_roster_data(res.event.id).await.unwrap();
        let [first, second] = &roster.sections[0].categories[..2] else { unreachable!() };
        let mix = crate::models::FestivalMixGroup {
            bagan_name: "FESTIVAL CAMPURAN".to_string(),
            primary_category_id: first.id,
            secondary_category_ids: vec![second.id],
        };
        t.db.save_festival_mix_groups(res.event.id, vec![mix]).await.unwrap();
        let tt = t.db.get_timetable_editor_data(res.event.id).await.unwrap();
        let session = tt.festival_session.expect("the raw demo event runs festival in the roster format");
        for s in &session {
            assert_eq!(s.category_list.iter().map(|c| c.athletes).sum::<usize>(), s.athletes, "tatami {}", s.tatami_number);
        }
        let listed: Vec<&str> = session.iter().flat_map(|s| s.category_list.iter().map(|c| c.nama.as_str())).collect();
        assert!(listed.contains(&first.nama.as_str()) && listed.contains(&second.nama.as_str()), "{listed:?}");

        // No sync queue pollution
        let queued: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM backend_syncqueue WHERE event_id = ?")
            .bind(res.event.id)
            .fetch_one(&t.pool())
            .await
            .unwrap();
        assert_eq!(queued, 0);
    }

    #[tokio::test]
    async fn demo_event_ready_preset_creates_brackets_results_repechage_bob_and_timetable() {
        let Some(t) = real_db_copy().await else { return };
        let res = t
            .db
            .create_demo_event(None, None, DemoEventPreset::Ready)
            .await
            .expect("ready demo event");

        assert_eq!(res.preset, "ready");
        assert_eq!(res.event.nama_event.as_deref(), Some(DEFAULT_DEMO_EVENT_NAME));
        assert!(res.bagans >= 25, "expected >= 25 bagans, got {}", res.bagans);
        assert!(res.finished_matches >= 25, "expected >= 25 finished matches, got {}", res.finished_matches);
        assert_eq!(res.timetable_days, 3);

        // Verify all key bracket kinds exist
        let bagans = t.db.get_bagans(res.event.id).await.unwrap();
        let kinds: std::collections::HashSet<String> = bagans
            .iter()
            .filter_map(|b| b.bagan_kind.clone())
            .collect();
        for expected in ["single", "pool", "final", "round_robin", "repechage", "bob", "festival"] {
            assert!(
                kinds.contains(expected),
                "missing bagan_kind '{}' in {:?}",
                expected,
                kinds
            );
        }

        // Verify 2-pool and 4-pool brackets exist
        let has_2pool = bagans.iter().any(|b| b.bagan_kind.as_deref() == Some("pool") && b.pool == 2);
        let has_4pool = bagans.iter().any(|b| b.bagan_kind.as_deref() == Some("pool") && b.pool == 4);
        assert!(has_2pool, "missing 2-pool bracket");
        assert!(has_4pool, "missing 4-pool bracket");

        // Verify summaries, booklet, timetable, and referee assignments all load cleanly
        let sum_bagan = t.db.get_summary_bagan(res.event.id).await.unwrap();
        assert!(sum_bagan.bagans.iter().any(|b| b.is_selesai && !b.winners.is_empty()));

        let sum_juara = t.db.get_summary_juara(res.event.id).await.unwrap();
        assert!(sum_juara.total_gold >= 6, "expected >= 6 golds, got {}", sum_juara.total_gold);
        assert!(!sum_juara.utusan_standings.is_empty());

        let booklet = t.db.get_results_booklet_data(res.event.id).await.unwrap();
        assert_eq!(booklet.event_info.logo.as_deref(), Some(FORKI_LOGO_PATH));
        assert!(!booklet.category_brackets.is_empty());

        let tt = t.db.get_timetable_editor_data(res.event.id).await.unwrap();
        assert_eq!(tt.days.len(), 3);
        assert_eq!(tt.summary.total_conflicts, 0, "nobody is due on two tatamis in one session");

        let assigned_wasits: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM backend_wasittatami WHERE event_id = ?")
            .bind(res.event.id)
            .fetch_one(&t.pool())
            .await
            .unwrap();
        assert_eq!(assigned_wasits, 18);

        // Verify undrawn categories remain for manual/auto drawing & festival auto-mix testing
        let cats = t.db.get_enriched_categories(res.event.id).await.unwrap();
        let undrawn_count = cats.iter().filter(|c| c.bagan_count == 0).count();
        assert!(undrawn_count >= 12, "expected >= 12 undrawn categories, got {}", undrawn_count);

        // No sync queue pollution
        let queued: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM backend_syncqueue WHERE event_id = ?")
            .bind(res.event.id)
            .fetch_one(&t.pool())
            .await
            .unwrap();
        assert_eq!(queued, 0);
    }

    #[tokio::test]
    async fn demo_event_has_every_age_and_athletes_in_several_categories() {
        let Some(t) = real_db_copy().await else { return };
        let res = t.db.create_demo_event(None, None, DemoEventPreset::Ready).await.unwrap();

        // name, contingent, category; team entries themselves ("TEAM ... CS") are not people
        let rows: Vec<(String, Option<i64>, String)> = sqlx::query_as(
            "SELECT a.nama_atlet, a.utusan_id, n.nama_nomor_tanding FROM backend_atlet a
             JOIN backend_nomortanding n ON n.id = a.nomor_tanding_id
             WHERE a.event_id = ? AND n.is_bob = 0
               AND (a.additional_code IS NULL OR a.additional_code LIKE 'MEMBER_%')",
        )
        .bind(res.event.id)
        .fetch_all(&t.pool())
        .await
        .unwrap();
        let mut entries: HashMap<(String, Option<i64>), Vec<String>> = HashMap::new();
        for (name, contingent, category) in rows {
            entries.entry((name, contingent)).or_default().push(category);
        }
        assert_eq!(entries.len(), res.people);
        assert!(res.people >= 300, "only {} athletes", res.people);
        let names: std::collections::HashSet<&String> = entries.keys().map(|k| &k.0).collect();
        assert_eq!(names.len(), entries.len(), "a name belongs to one person");

        let kind = |c: &str| (is_kata_cat(c), c.contains("BEREGU"));
        let with = |kinds: &[(bool, bool)]| {
            entries.values().filter(|cats| kinds.iter().all(|k| cats.iter().any(|c| kind(c) == *k))).count()
        };
        let (kata, kumite, team_kata, team_kumite) = ((true, false), (false, false), (true, true), (false, true));
        assert!(with(&[kata, kumite]) >= 60, "kata + kumite: {}", with(&[kata, kumite]));
        assert!(with(&[team_kata, team_kumite]) >= 15, "both teams: {}", with(&[team_kata, team_kumite]));
        assert!(with(&[kata, kumite, team_kata, team_kumite]) >= 5, "all four: {}", with(&[kata, kumite, team_kata, team_kumite]));
        for (who, cats) in &entries {
            let mut kinds: Vec<_> = cats.iter().map(|c| kind(c)).collect();
            kinds.sort();
            kinds.dedup();
            assert_eq!(kinds.len(), cats.len(), "{who:?} is twice in one kind: {cats:?}");
            let groups: std::collections::HashSet<String> = cats.iter().map(|c| group_of(c)).collect();
            assert_eq!(groups.len(), 1, "{who:?} is in two age groups: {cats:?}");
        }

        let bagans = t.db.get_bagans(res.event.id).await.unwrap();
        for age in ["PRA USIA DINI", "USIA DINI", "PRA PEMULA", "PEMULA", "KADET", "JUNIOR", "UNDER 21", "SENIOR"] {
            for sort in ["KATA", "KUMITE"] {
                let start = format!("TOURNAMENT {age} - {sort} ");
                assert!(entries.values().flatten().any(|c| c.starts_with(&start)), "nobody in {start}");
            }
        }
        for pools in [2, 4] {
            let n = bagans.iter().filter(|b| b.bagan_kind.as_deref() == Some("pool") && b.pool == pools).count();
            assert!(n >= 2, "only {n} brackets of {pools} pools");
        }
        if let Ok(path) = std::env::var("AMBRILINDO_DEMO_DUMP") {
            let tt = t.db.get_timetable_editor_data(res.event.id).await.unwrap();
            std::fs::write(path, serde_json::json!({ "result": res, "timetable": tt, "bagans": bagans }).to_string()).unwrap();
        }
    }

    #[tokio::test]
    async fn demo_event_works_multiple_times_with_unique_codes() {
        let Some(t) = real_db_copy().await else { return };
        let r1 = t.db.create_demo_event(None, None, DemoEventPreset::Raw).await.unwrap();
        let r2 = t.db.create_demo_event(None, None, DemoEventPreset::Raw).await.unwrap();
        assert_ne!(r1.event.id, r2.event.id);
        assert_ne!(r1.event.kode_event, r2.event.kode_event);
    }

    #[tokio::test]
    async fn demo_event_via_lan_rpc_command_works() {
        let Some(srv) = crate::test_support::server_on_real_copy().await else { return };
        let data = srv
            .ok(
                "create_demo_event",
                serde_json::json!({
                    "namaEvent": "DEMO VIA LAN",
                    "preset": "raw"
                }),
            )
            .await;
        assert_eq!(data["preset"], "raw");
        assert_eq!(data["event"]["nama_event"], "DEMO VIA LAN");
        assert_eq!(data["bagans"], 0);
        assert!(data["categories"].as_u64().unwrap_or(0) >= 30);
    }

    #[test]
    fn perguruan_catalog_matches_static_webp_files_on_disk() {
        let static_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../static/img/perguruan");
        assert!(static_dir.is_dir(), "missing static dir {:?}", static_dir);

        let forki_file = static_dir.join("forki.webp");
        assert!(forki_file.is_file(), "missing forki.webp");

        for &(name, path) in PERGURUAN_CATALOG {
            let rel = path.strip_prefix("/img/perguruan/").expect("prefix /img/perguruan/");
            let file = static_dir.join(rel);
            assert!(file.is_file(), "missing static webp for {}: {:?}", name, file);
            let bytes = std::fs::read(&file).expect("read webp");
            assert!(bytes.len() > 100 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP", "invalid webp: {:?}", file);
        }
    }
}
