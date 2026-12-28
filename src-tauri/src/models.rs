use serde::{Deserialize, Serialize};
use sqlx::FromRow;

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct Event {
    pub id: i64,
    pub nama_event: Option<String>,
    pub kode_event: Option<String>,
    pub is_live_sync_enabled: bool,
    /// The event open on the main laptop. Only told to other devices (see `server::events_for_devices`).
    #[sqlx(default)]
    #[serde(default)]
    pub is_open: bool,
}

/// What the landing page shows about an event before it is opened.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventOverview {
    pub event_id: i64,
    pub athletes: i64,
    pub contingents: i64,
    pub categories: i64,
    pub tatamis: i64,
    pub bagans: i64,
    pub total_matches: i64,
    pub finished_matches: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct NomorTanding {
    pub id: i64,
    pub event_id: Option<i64>,
    pub nama_nomor_tanding: Option<String>,
    pub is_bob: bool,
    pub has_vr: bool,
    // backend_nomortanding has no layout_type column (it lives on backend_bagan), so
    // category queries never select it. Without #[sqlx(default)] every NomorTanding
    // query fails with ColumnNotFound("layout_type").
    #[serde(default)]
    #[sqlx(default)]
    pub layout_type: Option<String>,
}

#[cfg(test)]
mod nomor_tanding_row_tests {
    use super::NomorTanding;

    #[tokio::test]
    async fn decodes_without_layout_type_column() {
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::query(
            "CREATE TABLE backend_nomortanding (id INTEGER PRIMARY KEY, nama_nomor_tanding varchar(50), event_id bigint, is_bob bool NOT NULL, has_vr bool NOT NULL)",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query("INSERT INTO backend_nomortanding VALUES (1, 'KATA PERORANGAN PUTRI', 14, 0, 1)")
            .execute(&pool)
            .await
            .unwrap();

        // Same SELECT as DatabaseManager::get_categories.
        let rows = sqlx::query_as::<_, NomorTanding>(
            "SELECT id, event_id, nama_nomor_tanding, is_bob, has_vr FROM backend_nomortanding WHERE event_id = ? ORDER BY nama_nomor_tanding ASC",
        )
        .bind(14_i64)
        .fetch_all(&pool)
        .await
        .expect("get_categories query must decode into NomorTanding");

        assert_eq!(rows.len(), 1);
        assert!(rows[0].has_vr);
        assert_eq!(rows[0].layout_type, None);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct Perguruan {
    pub id: i64,
    pub event_id: Option<i64>,
    pub nama_perguruan: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct EnrichedPerguruan {
    pub id: i64,
    pub event_id: Option<i64>,
    pub nama_perguruan: Option<String>,
    pub athlete_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct Utusan {
    pub id: i64,
    pub event_id: Option<i64>,
    pub nama_utusan: Option<String>,
    pub logo: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct EnrichedUtusan {
    pub id: i64,
    pub event_id: Option<i64>,
    pub nama_utusan: Option<String>,
    pub logo: Option<String>,
    pub athlete_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct Atlet {
    pub id: i64,
    pub event_id: Option<i64>,
    pub nama_atlet: Option<String>,
    pub nik: Option<String>,
    pub kode_atlet: Option<String>,
    pub additional_code: Option<String>,
    pub is_priority: bool,
    pub perguruan_id: Option<i64>,
    pub utusan_id: Option<i64>,
    pub nomor_tanding_id: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct EnrichedAtlet {
    pub id: i64,
    pub event_id: Option<i64>,
    pub nama_atlet: Option<String>,
    pub nik: Option<String>,
    pub kode_atlet: Option<String>,
    pub additional_code: Option<String>,
    pub is_priority: bool,
    pub perguruan_id: Option<i64>,
    pub perguruan_nama: Option<String>,
    pub utusan_id: Option<i64>,
    pub utusan_nama: Option<String>,
    pub utusan_logo: Option<String>,
    pub nomor_tanding_id: Option<i64>,
    pub nomor_tanding_nama: Option<String>,
    pub nomor_tanding_tipe: Option<String>,
    pub is_bob: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AthleteMutationInput {
    pub id: Option<i64>,
    pub event_id: i64,
    pub nama_atlet: String,
    pub nik: Option<String>,
    pub kode_atlet: Option<String>,
    pub additional_code: Option<String>,
    pub is_priority: bool,
    pub perguruan_id: Option<i64>,
    pub utusan_id: Option<i64>,
    pub nomor_tanding_id: Option<i64>,
    /// Late entry placed by hand in a running bracket (Edit Bagan): skips the
    /// "category already started" check.
    #[serde(default)]
    pub allow_late: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct Bagan {
    pub id: i64,
    pub event_id: Option<i64>,
    pub nama_bagan: Option<String>,
    pub nomor_tanding_id: Option<i64>,
    pub tipe_tanding: Option<String>, // '1' = Kata, '2' = Kumite
    pub juara_1_id: Option<i64>,
    pub juara_2_id: Option<i64>,
    pub juara_3a_id: Option<i64>,
    pub juara_3b_id: Option<i64>,
    pub peringkat_5_id: Option<i64>,
    pub peringkat_6_id: Option<i64>,
    pub peringkat_7_id: Option<i64>,
    pub peringkat_8_id: Option<i64>,
    pub round_robin: bool,
    pub pool: i32,
    pub kode: Option<String>,
    pub is_bob: bool,
    pub has_vr: bool,
    #[serde(default)]
    pub layout_type: Option<String>,
    /// Explicit bracket kind (A3): "single" | "pool" | "final" | "repechage" | "round_robin" | "festival" | "bob"
    #[serde(default)]
    #[sqlx(default)]
    pub bagan_kind: Option<String>,
    /// 0-based pool index (0=A .. 3=D) when `bagan_kind == "pool"`, else None.
    #[serde(default)]
    #[sqlx(default)]
    pub pool_index: Option<i32>,
    /// Total expected playable bouts in this bracket (computed by `get_bagans` / `get_bagan_by_id`).
    #[serde(default)]
    #[sqlx(default)]
    pub total_matches: i64,
    /// Number of finished (`selesai = 1`) bouts in this bracket.
    #[serde(default)]
    #[sqlx(default)]
    pub finished_matches: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct DetailBagan {
    pub id: i64,
    pub bagan_id: Option<i64>,
    pub round: Option<i32>,
    pub urutan: Option<i32>,
    pub atlet1_id: Option<i64>,
    pub atlet2_id: Option<i64>,
    pub score1: Option<String>,
    pub score2: Option<String>,
    pub scorekecil1: Option<String>,
    pub scorekecil2: Option<String>,
    pub vr1: bool,
    pub vr2: bool,
    pub kata1: Option<String>,
    pub kata2: Option<String>,
    pub pemenang: Option<String>, // '1' = Aka, '2' = Ao, '3' = Draw
    pub hantei: bool,
    pub selesai: bool,
    pub team: bool,
    pub assigned_tatami_id: Option<i64>,
    pub kode: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct EnrichedDetailBagan {
    pub id: i64,
    pub bagan_id: Option<i64>,
    pub round: Option<i32>,
    pub urutan: Option<i32>,
    pub atlet1_id: Option<i64>,
    pub atlet2_id: Option<i64>,
    pub score1: Option<String>,
    pub score2: Option<String>,
    pub scorekecil1: Option<String>,
    pub scorekecil2: Option<String>,
    pub vr1: bool,
    pub vr2: bool,
    pub kata1: Option<String>,
    pub kata2: Option<String>,
    pub pemenang: Option<String>,
    pub hantei: bool,
    pub selesai: bool,
    pub team: bool,
    pub assigned_tatami_id: Option<i64>,
    pub kode: Option<String>,
    pub atlet1_nama: Option<String>,
    pub atlet1_kontingen: Option<String>,
    pub atlet1_logo: Option<String>,
    pub atlet1_is_priority: Option<bool>,
    pub atlet2_nama: Option<String>,
    pub atlet2_kontingen: Option<String>,
    pub atlet2_logo: Option<String>,
    pub atlet2_is_priority: Option<bool>,
    /// Bracket name (only some queries fill it; the LO Kata list uses it to skip kumite)
    #[sqlx(default)]
    pub nama_bagan: Option<String>,
    /// WKF Kumite persisted metadata: "1" (AKA) | "2" (AO) | None
    #[serde(default)]
    #[sqlx(default)]
    pub senshu: Option<String>,
    /// WKF Kumite AKA penalties JSON (e.g. `{"c1":true,"c2":false,"c3":false,"hc":false,"h":false}`)
    #[serde(default)]
    #[sqlx(default)]
    pub penalties1: Option<String>,
    /// WKF Kumite AO penalties JSON
    #[serde(default)]
    #[sqlx(default)]
    pub penalties2: Option<String>,
    /// Win reason: "normal" | "8_point" | "hansoku" | "kiken" | "shikkaku" | "hantei" | "senshu" | "draw"
    #[serde(default)]
    #[sqlx(default)]
    pub win_reason: Option<String>,
    /// Kumite techniques of each corner in the order scored, as a JSON array of point values
    /// (1 Yuko, 2 Waza-ari, 3 Ippon). Empty on bouts scored before this was recorded.
    #[serde(default)]
    #[sqlx(default)]
    pub techniques1: Option<String>,
    #[serde(default)]
    #[sqlx(default)]
    pub techniques2: Option<String>,
    /// Whether the parent bracket has Video Review active (filled by live tatami queries)
    #[serde(default)]
    #[sqlx(default)]
    pub has_vr: bool,
    /// Bracket discipline: "1" (Kata) | "2" (Kumite) (filled by live tatami queries)
    #[serde(default)]
    #[sqlx(default)]
    pub tipe_tanding: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow, Default)]
pub struct Tatami {
    pub id: i64,
    pub event_id: Option<i64>,
    pub tatami_number: Option<i32>,
    pub detail_bagan_id: Option<i64>,
    #[sqlx(default)]
    pub bagan_id: Option<i64>,
    #[sqlx(default)]
    pub nama_bagan: Option<String>,
    // Running match details for the Tatami channel (only while a match runs)
    #[sqlx(default)]
    pub urutan: Option<i64>,
    #[sqlx(default)]
    pub atlet1_nama: Option<String>,
    #[sqlx(default)]
    pub atlet1_kontingen: Option<String>,
    #[sqlx(default)]
    pub atlet2_nama: Option<String>,
    #[sqlx(default)]
    pub atlet2_kontingen: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct Score {
    pub id: i64,
    pub detail_bagan_id: Option<i64>,
    pub atlet: Option<i32>,
    pub score1: Option<String>,
    pub score2: Option<String>,
    pub score3: Option<String>,
    pub score4: Option<String>,
    pub score5: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct Matchup {
    pub id: i64,
    pub bagan_id: Option<i64>,
    pub detail_bagan_id: Option<i64>,
    pub db_id: Option<i64>,
    pub round: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct Role {
    pub id: i64,
    pub user_id: i64,
    pub role_type: String, // 'admin', 'admin_tatami', 'jury'
    pub event_id: Option<i64>,
    pub tatami_id: Option<i64>,
    pub jury_number: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct Wasit {
    pub id: i64,
    pub event_id: i64,
    pub nama_wasit: String,
    pub perguruan_id: Option<i64>,
    pub kab_kota: Option<String>,
    pub lisensi: Option<String>,
    pub no_lisensi: Option<String>,
    pub is_active: bool,
    /// media path of the referee's photo (webp), e.g. "foto_wasit/wasit_12_surya.webp"
    #[sqlx(default)]
    pub foto: Option<String>,
    /// free note from the import, e.g. "CHIEF REFEREE"
    #[sqlx(default)]
    pub keterangan: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct EnrichedWasit {
    pub id: i64,
    pub event_id: i64,
    pub nama_wasit: String,
    pub perguruan_id: Option<i64>,
    pub nama_perguruan: Option<String>,
    pub kab_kota: Option<String>,
    pub lisensi: Option<String>,
    pub no_lisensi: Option<String>,
    pub is_active: bool,
    pub assigned_tatami_id: Option<i64>,
    pub assigned_tatami_number: Option<i32>,
    pub assigned_posisi: Option<String>,
    #[sqlx(default)]
    pub foto: Option<String>,
    #[sqlx(default)]
    pub keterangan: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct WasitTatami {
    pub id: i64,
    pub event_id: i64,
    pub tatami_id: i64,
    pub wasit_id: i64,
    pub posisi: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct EnrichedWasitTatami {
    pub id: i64,
    pub event_id: i64,
    pub tatami_id: i64,
    pub tatami_number: Option<i32>,
    pub wasit_id: i64,
    pub nama_wasit: String,
    pub lisensi: Option<String>,
    pub no_lisensi: Option<String>,
    pub perguruan_id: Option<i64>,
    pub nama_perguruan: Option<String>,
    pub kab_kota: Option<String>,
    pub posisi: String,
    pub assigned_at: Option<String>,
    #[sqlx(default)]
    pub foto: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WasitConflict {
    pub wasit_id: i64,
    pub nama_wasit: String,
    pub posisi: String,
    pub conflict_type: String, // "perguruan" | "kontingen_daerah"
    pub reason: String,
    pub detail_bagan_id: Option<i64>,
    pub match_kode: Option<String>,
    pub athlete_side: String, // "AKA" | "AO"
    pub athlete_name: String,
    pub conflicting_value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TatamiPanelOverview {
    pub tatami_id: i64,
    pub tatami_number: i32,
    pub active_match: Option<EnrichedDetailBagan>,
    pub category_name: Option<String>,
    pub assignments: Vec<EnrichedWasitTatami>,
    pub conflicts: Vec<WasitConflict>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveWasitInput {
    pub id: Option<i64>,
    pub event_id: i64,
    pub nama_wasit: String,
    pub perguruan_id: Option<i64>,
    pub kab_kota: Option<String>,
    pub lisensi: Option<String>,
    pub no_lisensi: Option<String>,
    pub is_active: bool,
    #[serde(default)]
    pub keterangan: Option<String>,
}

/// One referee row read from an Excel / CSV import, with what the import will do
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WasitImportRow {
    pub nama: String,
    #[serde(default)]
    pub perguruan: Option<String>,
    #[serde(default)]
    pub kab_kota: Option<String>,
    #[serde(default)]
    pub lisensi: Option<String>,
    #[serde(default)]
    pub no_lisensi: Option<String>,
    #[serde(default)]
    pub keterangan: Option<String>,
    /// "baru" | "ubah" | "sama" | "duplikat" (preview only)
    #[serde(default)]
    pub action: String,
    #[serde(default)]
    pub existing_id: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WasitImportPreview {
    pub rows: Vec<WasitImportRow>,
    /// detected columns, e.g. ["Nama → nama", "Kab/Kota → kab_kota"]
    pub columns: Vec<String>,
    pub sheet: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WasitImportSummary {
    pub created: i64,
    pub updated: i64,
    pub unchanged: i64,
    pub perguruan_created: i64,
}

/// A referee seated on one bout (backend_wasitdetailbagan)
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct BoutWasit {
    pub wasit_id: i64,
    pub posisi: String,
    pub nama_wasit: String,
    pub perguruan_id: Option<i64>,
    pub nama_perguruan: Option<String>,
    pub kab_kota: Option<String>,
    pub lisensi: Option<String>,
    pub foto: Option<String>,
}

/// Everything a tablet needs to show and edit one bout's referee panel
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoutPanel {
    pub match_id: i64,
    pub event_id: i64,
    pub tatami_id: Option<i64>,
    pub tatami_number: i32,
    pub category: Option<String>,
    /// per-bout panel (used when `custom`; otherwise the bout uses the tatami team)
    pub bout: Vec<BoutWasit>,
    /// the bout has its own panel (`bout`, possibly empty) instead of the tatami team
    pub custom: bool,
    /// judges of this bout (kumite 2/4, kata 3/5/7); None = the tatami default
    pub judges: Option<i64>,
    /// the tatami's default number of judges
    pub tatami_kumite_judges: Option<i64>,
    pub tatami_kata_judges: Option<i64>,
    /// the tatami's team
    pub team: Vec<EnrichedWasitTatami>,
    pub aka_perguruan: Option<String>,
    pub aka_utusan: Option<String>,
    pub ao_perguruan: Option<String>,
    pub ao_utusan: Option<String>,
    /// bout to copy officials from: the one before in this bagan, else the last one set on this tatami
    pub prev_match_id: Option<i64>,
    pub prev_label: Option<String>,
    /// approval of the officials: draft | submitted | pending | approved
    pub status: String,
    /// why the chief referee rejected it (shown until it is submitted again)
    pub reject_note: Option<String>,
    /// the event needs the chief referee's approval before a bout starts
    pub require_chief_approval: bool,
    pub aka_nama: Option<String>,
    pub ao_nama: Option<String>,
    pub round: Option<i64>,
    pub urutan: Option<i64>,
    /// the chief referee changed the submitted officials (and approved them)
    pub revised_note: Option<String>,
    pub revised_at: Option<String>,
    /// version of the seats (0 = never saved); saves send it back to detect a newer edit
    pub rev: i64,
}

/// A referee seated in a bout that runs (or is about to run) on a tatami: picking them
/// for another tatami at the same time is a double booking.
#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct RefereeBusy {
    pub wasit_id: i64,
    pub tatami_number: i64,
    pub match_id: i64,
    pub urutan: Option<i64>,
    pub category: Option<String>,
    /// "aktif" = the bout open on that tatami now; "antri" = waiting for / approved by the chief referee
    pub kind: String,
}

/// What the control panel learns when it wants to start a bout
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoutApprovalState {
    pub required: bool,
    pub status: String,
    pub reject_note: Option<String>,
}

/// Status of one bout on a bracket (Tatami Manager badges)
#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct BoutStatusRow {
    pub match_id: i64,
    pub status: String,
    pub reject_note: Option<String>,
    /// set when the chief referee revised the officials (until the bout changes again)
    pub revised_at: Option<String>,
    pub revised_note: Option<String>,
    /// the Tatami Manager has seen the revision
    pub revised_seen: bool,
}

/// A chief referee revision the Tatami Manager of that tatami has not seen yet
#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct RevisionNotice {
    pub match_id: i64,
    pub bagan_id: Option<i64>,
    pub tatami_number: Option<i64>,
    pub category: Option<String>,
    pub urutan: Option<i64>,
    pub aka_nama: Option<String>,
    pub ao_nama: Option<String>,
    pub note: Option<String>,
    pub at: Option<String>,
}

/// A bout waiting for the chief referee
#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ApprovalQueueItem {
    pub match_id: i64,
    pub tatami_number: Option<i64>,
    pub status: String,
    pub status_at: Option<String>,
    pub category: Option<String>,
}

/// One step of the approval history
#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ApprovalLogItem {
    pub id: i64,
    pub match_id: i64,
    pub tatami_number: Option<i64>,
    pub action: String,
    pub note: Option<String>,
    pub at: String,
    pub category: Option<String>,
    pub urutan: Option<i64>,
    pub aka_nama: Option<String>,
    pub ao_nama: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApprovalQueue {
    pub pending: Vec<ApprovalQueueItem>,
    pub recent: Vec<ApprovalLogItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventRefereeSettings {
    pub require_chief_approval: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoutSeatInput {
    pub posisi: String,
    pub wasit_id: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssignWasitTatamiInput {
    pub event_id: i64,
    pub tatami_id: i64,
    pub wasit_id: i64,
    pub posisi: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutoAssignPanelInput {
    pub event_id: i64,
    pub tatami_id: i64,
    pub wasit_ids: Vec<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct WasitDetailBagan {
    pub id: i64,
    pub event_id: i64,
    pub detail_bagan_id: i64,
    pub wasit_id: i64,
    pub posisi: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct TimetableDay {
    pub id: i64,
    pub event_id: i64,
    pub order: i32,
    pub tanggal: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct TimetableRow {
    pub id: i64,
    pub day_id: Option<i64>,
    pub order: i32,
    pub row_type: String, // 'slot', 'label'
    pub time_label: String,
    pub label_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct TimetableCell {
    pub id: i64,
    pub row_id: i64,
    pub tatami_id: i64,
    pub nomor_tanding_id: Option<i64>,
    pub custom_text: String,
    /// Part of a category split over tatamis (`crate::db::SPLIT_PARTS`); None = whole category.
    pub part: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct KopSurat {
    pub id: i64,
    pub event_id: i64,
    pub logo: Option<String>,
    pub nama_organisasi: String,
    pub alamat: String,
    pub kontak: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct EventKeterangan {
    pub id: i64,
    pub event_id: i64,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct SyncQueueItem {
    pub id: i64,
    pub event_id: Option<i64>,
    pub endpoint: String,
    pub payload: String, // Stored as JSON string
    pub status: String,   // 'pending', 'processing', 'synced', 'failed', 'abandoned'
    pub retry_count: i32,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DrawingCategoryInfo {
    pub id: i64,
    pub event_id: i64,
    pub nama_nomor_tanding: String,
    pub athlete_count: i64,
    pub bagan_count: i64,
    pub has_vr: bool,
    pub is_kumite: bool,
    pub is_beregu: bool,
    /// Registered after the drawing: in the category but in none of its bagans.
    #[serde(default)]
    pub athletes_not_in_bagan: i64,
    /// Finished bouts in the category's bagans (a redraw would erase them).
    #[serde(default)]
    pub finished_matches: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct EnrichedNomorTanding {
    pub id: i64,
    pub event_id: Option<i64>,
    pub nama_nomor_tanding: Option<String>,
    pub is_bob: bool,
    pub has_vr: bool,
    pub athlete_count: i64,
    pub bagan_count: i64,
    pub first_bagan_id: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CategoryMutationInput {
    pub id: Option<i64>,
    pub event_id: i64,
    pub nama_nomor_tanding: String,
    pub is_bob: bool,
    pub has_vr: bool,
    #[serde(default)]
    pub layout_type: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DrawingSummary {
    pub categories_processed: usize,
    pub bagans_created: usize,
    pub total_matches: usize,
    pub total_collisions: usize,
}

/// One athlete of a category, as shown in the manual drawing pool.
#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ManualDrawingAthlete {
    pub id: i64,
    pub nama_atlet: Option<String>,
    pub is_priority: bool,
    pub utusan_id: Option<i64>,
    pub utusan_nama: Option<String>,
    pub perguruan_id: Option<i64>,
    pub perguruan_nama: Option<String>,
}

/// Manual drawing: where the operator put one athlete in round 1.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManualSlotInput {
    pub atlet_id: i64,
    /// Round-1 match, 1..=8.
    pub match_num: u32,
    /// 1 = atlet1 (top), 2 = atlet2 (bottom).
    pub position: u8,
    /// Pool 1..=4 (A..D) when the category is drawn in pools; 1 for a single bracket.
    #[serde(default = "first_pool")]
    pub pool: u8,
}

fn first_pool() -> u8 {
    1
}

/// One bout of the manual drawing preview (nothing saved yet).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManualPreviewMatch {
    /// Pool 1..=4 (A..D); 1 for a single bracket.
    pub pool: u8,
    pub round: u32,
    pub urutan: u32,
    pub atlet1_id: Option<i64>,
    pub atlet2_id: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManualBracketPreview {
    pub matches: Vec<ManualPreviewMatch>,
    /// Round-1 bouts between athletes of the same kontingen or perguruan.
    pub collisions: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveMatchInput {
    pub match_id: i64,
    pub bagan_id: i64,
    pub score1: Option<String>,
    pub score2: Option<String>,
    pub scorekecil1: Option<String>,
    pub scorekecil2: Option<String>,
    pub pemenang: Option<String>,
    pub kata1: Option<String>,
    pub kata2: Option<String>,
    pub vr1: bool,
    pub vr2: bool,
    pub hantei: bool,
    pub selesai: bool,
    /// Kata: the 5 or 7 judges' scores per side as a JSON array of strings
    /// (e.g. `["8.2","7.9","8.0","8.1","7.6"]`). None leaves the stored value as is.
    #[serde(default)]
    pub juri_scores1: Option<String>,
    #[serde(default)]
    pub juri_scores2: Option<String>,
    /// WKF Kumite persisted metadata ("1" = AKA, "2" = AO, "" = cleared, None = leave unchanged)
    #[serde(default)]
    pub senshu: Option<String>,
    #[serde(default)]
    pub penalties1: Option<String>,
    #[serde(default)]
    pub penalties2: Option<String>,
    #[serde(default)]
    pub win_reason: Option<String>,
    /// Kumite techniques per corner, JSON array of 1 / 2 / 3 ("" = cleared, None = leave unchanged)
    #[serde(default)]
    pub techniques1: Option<String>,
    #[serde(default)]
    pub techniques2: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PodiumAthlete {
    pub id: i64,
    pub name: String,
    pub contingent: String,
    pub logo: Option<String>,
    pub is_priority: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BaganPodium {
    pub j1: Option<PodiumAthlete>,
    pub j2: Option<PodiumAthlete>,
    pub j3a: Option<PodiumAthlete>,
    pub j3b: Option<PodiumAthlete>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateMatchAthletesInput {
    pub match_id: i64,
    pub atlet1_id: Option<i64>,
    pub atlet2_id: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SummaryWinnerAthlete {
    pub juara: String, // "1", "2", "3a", "3b"
    pub nama_atlet: String,
    pub utusan_nama: String,
    pub perguruan_nama: String,
    pub bagan_nama: String,
    pub bagan_kode: Option<String>,
    pub is_counted: bool,
    pub keterangan: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StandingItem {
    pub id: i64,
    pub rank: usize,
    pub nama: String,
    pub logo: Option<String>,
    pub gold: i64,
    pub silver: i64,
    pub bronze: i64,
    pub total: i64,
    pub uncounted_gold: i64,
    pub winners: Vec<SummaryWinnerAthlete>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SummaryJuaraResult {
    pub event_name: String,
    pub utusan_standings: Vec<StandingItem>,
    pub perguruan_standings: Vec<StandingItem>,
    pub total_gold: i64,
    pub total_silver: i64,
    pub total_bronze: i64,
    pub total_uncounted: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SummaryBaganWinner {
    pub juara: String, // "1", "2", "3a", "3b"
    pub athlete_id: i64,
    pub nama_atlet: String,
    pub perguruan_nama: String,
    pub utusan_nama: String,
    pub logo: Option<String>,
    pub is_uncounted: bool,
    /// Team entries (beregu): the members' names, when the team's members are known
    /// (pulled from the web as MEMBER_B_<team>_<n>). Empty for individuals.
    #[serde(default)]
    pub members: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SummaryBaganItem {
    pub id: i64,
    pub kode: String,
    pub nama_bagan: String,
    pub tipe_tanding: String, // "1" = Kata, "2" = Kumite
    pub is_selesai: bool,
    pub winners: Vec<SummaryBaganWinner>,
}

/// A Jadwal day, for print filters (Day 1, Day 2, ...).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimetableDayOption {
    pub id: i64,
    pub order: i32,
    pub label: String,
}

/// The brackets played on one tatami on one Jadwal day, in roster order.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BracketGroup {
    pub day_id: i64,
    pub day_order: i32,
    pub day_label: String,
    /// raw date of the day (e.g. "2026-11-19"), if set
    pub day_date: Option<String>,
    pub tatami_id: i64,
    pub tatami_number: i64,
    pub bagan_ids: Vec<i64>,
}

/// Which Jadwal days each bagan is played on (split categories: the day of each part).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BaganDaysResult {
    pub days: Vec<TimetableDayOption>,
    /// bagan id -> day ids
    pub bagan_days: std::collections::HashMap<i64, Vec<i64>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SummaryBaganResult {
    pub event_name: String,
    pub total_bagans: usize,
    pub completed_bagans: usize,
    pub total_gold: usize,
    pub total_silver: usize,
    pub total_bronze: usize,
    pub bagans: Vec<SummaryBaganItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnrichedTimetableCell {
    pub id: i64,
    pub row_id: i64,
    pub tatami_id: i64,
    pub tatami_number: i32,
    pub nomor_tanding_id: Option<i64>,
    pub nomor_tanding_nama: Option<String>,
    pub custom_text: String,
    pub atlet_count: i64,
    pub matches: i64,
    pub discipline: String, // "kata" | "kumite"
    pub est_duration_minutes: i64,
    pub progress_status: String, // "belum_disentuh" | "running" | "selesai" | "festival" | "break"
    pub progress_pct: f64,
    pub finished_matches: i64,
    pub remaining_matches: i64,
    pub is_festival: bool,
    pub is_break: bool,
    /// Part of a category split over tatamis ("top", "bottom", "final", "top_final",
    /// "bottom_final"); None = the whole category. Counts above are for this part only.
    #[serde(default)]
    pub part: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AthleteConflictDetail {
    pub athlete_name: String,
    pub tatami1_number: i32,
    pub category1_id: i64,
    pub category1_name: String,
    pub tatami2_number: i32,
    pub category2_id: i64,
    pub category2_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnrichedTimetableRow {
    pub id: i64,
    pub day_id: i64,
    pub order: i32,
    pub row_type: String,
    pub time_label: String,
    pub label_text: String,
    pub cells: Vec<EnrichedTimetableCell>,
    pub conflicts: Vec<AthleteConflictDetail>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnrichedTimetableDay {
    pub id: i64,
    pub event_id: i64,
    pub order: i32,
    pub tanggal: Option<String>,
    pub label: String,
    pub rows: Vec<EnrichedTimetableRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimetableCategoryOption {
    pub id: i64,
    pub nama: String,
    pub age_group: String,
    pub atlet_count: i64,
    pub matches: i64,
    pub discipline: String,
    pub est_duration_minutes: i64,
    pub is_festival: bool,
    pub progress_status: String,
    pub progress_pct: f64,
    pub is_assigned: bool,
    pub assigned_tatami: Option<i32>,
    pub assigned_day_order: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TatamiLiveStatus {
    pub tatami_id: i64,
    pub tatami_number: i32,
    pub is_running: bool,
    pub category_name: Option<String>,
    pub round: Option<i32>,
    pub urutan: Option<i32>,
    pub atlet1_name: Option<String>,
    pub atlet2_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimetableProgressSummary {
    pub total_matches: i64,
    pub finished_matches: i64,
    pub remaining_matches: i64,
    pub running_categories_count: usize,
    pub finished_categories_count: usize,
    pub unstarted_categories_count: usize,
    pub total_categories_count: usize,
    pub overall_pct: f64,
    pub total_conflicts: usize,
    pub tatamis_live: Vec<TatamiLiveStatus>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimetableEditorData {
    pub event_id: i64,
    pub event_name: String,
    pub tatamis: Vec<Tatami>,
    pub days: Vec<EnrichedTimetableDay>,
    pub categories: Vec<TimetableCategoryOption>,
    pub summary: TimetableProgressSummary,
    pub kop_surat: Option<KopSurat>,
    pub nt_athletes: std::collections::HashMap<i64, Vec<String>>,
    /// Set when the event runs festival in the roster format: festival is then scheduled as
    /// one "FESTIVAL" session per tatami (from the roster's tatami split), not per category.
    #[serde(default)]
    pub festival_session: Option<Vec<FestivalSessionTatami>>,
}

/// Festival load of one tatami in the roster format.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FestivalSessionTatami {
    pub tatami_id: i64,
    pub tatami_number: i64,
    pub categories: usize,
    pub athletes: usize,
    /// Roster rows (1-vs-1 pairs, an athlete without opponent counts as one).
    pub matches: usize,
    pub est_minutes: i64,
    /// Categories in playing order, for the printed roster. A mixed group is listed as the
    /// categories it was made from: that is the name parents and coaches look for.
    #[serde(default)]
    pub category_list: Vec<FestivalSessionCategory>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FestivalSessionCategory {
    pub nama: String,
    pub athletes: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveTimetableCellInput {
    pub tatami_id: i64,
    pub nomor_tanding_id: Option<i64>,
    pub custom_text: String,
    #[serde(default)]
    pub part: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveTimetableRowInput {
    pub id: Option<i64>,
    pub order: i32,
    pub row_type: String,
    pub time_label: String,
    pub label_text: String,
    pub cells: Vec<SaveTimetableCellInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveTimetableDayInput {
    pub day_id: i64,
    pub tanggal: Option<String>,
    pub rows: Vec<SaveTimetableRowInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveTimetablePayload {
    pub days: Vec<SaveTimetableDayInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TatamiBookletCategory {
    pub match_seq: usize,
    pub category_id: i64,
    pub category_name: String,
    pub discipline: String,
    pub matches_count: i64,
    pub athletes_count: i64,
    pub bagan_id: Option<i64>,
    pub bagan_kode: Option<String>,
    pub bagan_nama: Option<String>,
    pub tipe_tanding: Option<String>,
    pub winners: Vec<SummaryBaganWinner>,
    pub matches: Vec<EnrichedDetailBagan>,
    /// Bagan pool (0 = final bagan, 1 = single, 2/4 = pool bagan; festival = group count).
    /// Needed to print the bracket with the same labels as the bagan channel.
    #[serde(default)]
    pub bagan_pool: Option<i64>,
    #[serde(default)]
    pub bagan_layout_type: Option<String>,
    /// Part of a split category this tatami plays (see `EnrichedTimetableCell::part`).
    #[serde(default)]
    pub part: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TatamiBookletData {
    pub event_id: i64,
    pub event_name: String,
    pub kop_surat: Option<KopSurat>,
    pub tatami_id: i64,
    pub tatami_number: i64,
    pub day_id: i64,
    pub day_order: i32,
    pub day_label: String,
    pub day_date: Option<String>,
    pub unscheduled_list: Vec<String>,
    pub ordered_categories: Vec<TatamiBookletCategory>,
}

// --- FESTIVAL ROSTER MODELS ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FestivalAthlete {
    pub id: i64,
    pub nama: String,
    pub perguruan: String,
    pub utusan: String,
    pub jenis_kelamin: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FestivalMatch {
    pub match_num: usize,
    pub aka: FestivalAthlete,
    pub ao: Option<FestivalAthlete>,
    pub is_clash: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FestivalCategory {
    pub id: i64,
    pub nama: String,
    pub display_name: String,
    pub discipline: String, // "kata" | "kumite"
    pub tatami_id: i64,
    pub matches: Vec<FestivalMatch>,
    pub atlet_count: usize,
    pub match_count: usize,
    /// Categories merged into this one by a mix group (primary first). Empty when not mixed.
    #[serde(default)]
    pub mixed_from: Vec<FestivalMixMember>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FestivalMixMember {
    pub id: i64,
    pub nama: String,
    pub atlet_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FestivalTatamiSection {
    pub tatami_id: i64,
    pub tatami_number: i64,
    pub categories: Vec<FestivalCategory>,
    pub total_athletes: usize,
    pub total_matches: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FestivalRosterData {
    pub event_id: i64,
    pub event_name: String,
    pub tatamis: Vec<Tatami>,
    pub sections: Vec<FestivalTatamiSection>,
    pub total_categories: usize,
    pub total_athletes: usize,
    pub total_matches: usize,
    pub total_clashes: usize,
    pub kop_surat: Option<KopSurat>,
    /// The categories of each tatami are in the order somebody chose, not by kata/kumite and age.
    #[serde(default)]
    pub manual_order: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FestivalMixGroup {
    pub primary_category_id: i64,
    pub secondary_category_ids: Vec<i64>,
    pub bagan_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FestivalRosterState {
    pub tatami_assignments: std::collections::HashMap<String, Vec<i64>>, // tatami_id -> [nt_id]
    pub athlete_pairings: std::collections::HashMap<String, Vec<i64>>,  // nt_id -> [athlete_id]
    #[serde(default)]
    pub mix_groups: Vec<FestivalMixGroup>,
    /// "roster" or "bagan". None = never chosen (older files); resolved from the event's data.
    #[serde(default)]
    pub format: Option<String>,
    /// Some(true): keep `tatami_assignments` in the saved order. None on a save = leave as it was.
    #[serde(default)]
    pub manual_order: Option<bool>,
}

/// Festival format of an event, plus what switching to the roster format would remove.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FestivalFormatInfo {
    pub format: String,
    pub festival_bagan_count: i64,
    pub finished_match_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FestivalBookletCategory {
    pub category_id: i64,
    pub category_name: String,
    pub discipline: String,
    pub tatami_id: i64,
    pub tatami_number: i64,
    pub bagan_id: Option<i64>,
    pub bagan_kode: Option<String>,
    pub bagan_nama: Option<String>,
    pub pool: i64,
    pub tipe_tanding: Option<String>,
    pub athletes_count: i64,
    pub matches: Vec<EnrichedDetailBagan>,
    #[serde(default)]
    pub layout_type: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FestivalBookletData {
    pub event_id: i64,
    pub event_name: String,
    pub venue: Option<String>,
    pub event_date: Option<String>,
    pub kop_surat: Option<KopSurat>,
    pub tatamis: Vec<Tatami>,
    pub selected_tatami_id: Option<i64>,
    pub categories: Vec<FestivalBookletCategory>,
}

// --- TEAM KUMITE (KUMITE BEREGU) MODELS ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TeamBoutItem {
    pub matchup_id: i64,
    pub round: i32, // Bout 1, 2, 3...
    pub bout_id: i64,
    pub atlet1_id: Option<i64>,
    pub atlet1_nama: Option<String>,
    pub atlet1_kontingen: Option<String>,
    pub atlet2_id: Option<i64>,
    pub atlet2_nama: Option<String>,
    pub atlet2_kontingen: Option<String>,
    pub score1: Option<String>,
    pub score2: Option<String>,
    pub scorekecil1: Option<String>,
    pub scorekecil2: Option<String>,
    pub pemenang: Option<String>, // '1', '2', '3' (Draw)
    pub selesai: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TeamCandidateAthlete {
    pub id: i64,
    pub nama_atlet: String,
    pub perguruan_nama: Option<String>,
    pub utusan_nama: Option<String>,
    /// registered in this team category (nomor tanding), i.e. a team member
    #[serde(default)]
    pub same_nomor: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TeamMatchInfo {
    pub is_team_match: bool,
    pub parent_match_id: i64,
    pub active_bout_id: i64,
    pub active_bout_round: i32,
    pub team_aka_name: String,
    pub team_ao_name: String,
    pub team_aka_utusan: String,
    pub team_ao_utusan: String,
    pub team_aka_logo: Option<String>,
    pub team_ao_logo: Option<String>,
    pub team_aka_score: i32,      // Bouts won
    pub team_ao_score: i32,       // Bouts won
    pub team_draw_count: i32,     // Bouts tied
    pub team_aka_points: i32,     // Aggregate points
    pub team_ao_points: i32,      // Aggregate points
    pub bouts: Vec<TeamBoutItem>,
    pub candidate_atlets_aka: Vec<TeamCandidateAthlete>,
    pub candidate_atlets_ao: Vec<TeamCandidateAthlete>,
    pub is_finished: bool,
    pub winner_team: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssignBoutAthletesInput {
    pub bout_id: i64,
    pub aka_atlet_id: Option<i64>,
    pub ao_atlet_id: Option<i64>,
    pub aka_custom_name: Option<String>,
    pub ao_custom_name: Option<String>,
}




#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepechageInfo {
    pub main_bagan_id: i64,
    pub is_finalists_ready: bool,
    pub finalist1_id: Option<i64>,
    pub finalist1_name: Option<String>,
    pub finalist2_id: Option<i64>,
    pub finalist2_name: Option<String>,
    pub pool_a_losers: Vec<String>,
    pub pool_b_losers: Vec<String>,
    pub repechage_bagan_id: Option<i64>,
    pub repechage_bagan_name: Option<String>,
    pub can_generate: bool,
    /// a bout of the repechage bagan is finished: it can no longer be generated again
    #[serde(default)]
    pub repechage_started: bool,
    /// why it cannot be generated yet (shown on the disabled button)
    #[serde(default)]
    pub blocked_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepechageResult {
    pub repechage_bagan_id: i64,
    pub nama_bagan: String,
    pub matches_created: usize,
    pub pool_a_count: usize,
    pub pool_b_count: usize,
    pub message: String,
}


#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RoundRobinAthleteStanding {
    pub athlete_id: i64,
    pub athlete_name: String,
    pub utusan_name: String,
    pub perguruan_name: String,
    pub logo: Option<String>,
    pub played: i32,
    pub won: i32,
    pub lost: i32,
    pub drawn: i32,
    pub points_for: i32,
    pub points_against: i32,
    pub points_diff: i32,
    pub standings_points: f32,
    pub rank: i32,
    /// Points earned against the athletes with the same standings points (0 when alone)
    pub head_to_head: i32,
    pub yuko_for: i32,
    pub waza_for: i32,
    pub ippon_for: i32,
    pub yuko_against: i32,
    pub waza_against: i32,
    pub ippon_against: i32,
    /// Finished bouts whose techniques were recorded; below `played`, the counts are partial
    pub technique_bouts: i32,
    /// Belt of each bout in playing order ("AKA" / "AO")
    pub belt_sequence: Vec<String>,
    pub belt_changes: i32,
    /// Same number = equal on every ranking rule; None when the rules separate the athlete
    pub tie_group: Option<i32>,
    /// The operator already decided the order of this tie group
    pub tie_decided: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RoundRobinMatrixCell {
    pub match_id: Option<i64>,
    pub round: i32,
    pub urutan: i32,
    pub row_athlete_id: i64,
    pub col_athlete_id: i64,
    pub is_self: bool,
    pub is_finished: bool,
    pub winner_id: Option<i64>,
    pub row_score: Option<String>,
    pub col_score: Option<String>,
    pub row_result: Option<String>,
    /// Standings points the row athlete got from this bout (3 / 1 / 0), None until finished
    pub row_points: Option<i32>,
    /// Belt of the row athlete in this bout: "AKA" | "AO"
    pub row_belt: Option<String>,
    /// Bout number in playing order (1 = first bout of the bracket)
    pub bout_number: i32,
    pub assigned_tatami_id: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoundRobinData {
    pub bagan_id: i64,
    pub nama_bagan: String,
    pub nomor_tanding_id: Option<i64>,
    pub nomor_tanding_name: Option<String>,
    pub athletes: Vec<EnrichedAtlet>,
    pub standings: Vec<RoundRobinAthleteStanding>,
    pub matrix_rows: Vec<Vec<RoundRobinMatrixCell>>,
    pub total_matches: usize,
    pub finished_matches: usize,
    pub is_completed: bool,
    /// All bouts are done but a tie on every rule still decides a medal: the operator must order it
    pub needs_tiebreak: bool,
    pub is_kata: bool,
    pub total_rounds: i32,
    pub podium: BaganPodium,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarshallingMatchItem {
    pub match_id: i64,
    pub bagan_id: Option<i64>,
    pub category_name: String,
    pub round: i32,
    pub urutan: i32,
    pub kode: Option<String>,
    pub atlet1_nama: String,
    pub atlet1_kontingen: String,
    pub atlet1_perguruan: Option<String>,
    pub atlet2_nama: String,
    pub atlet2_kontingen: String,
    pub atlet2_perguruan: Option<String>,
    pub status: String, // "LIVE" | "CALL_1" | "CALL_2" | "PREPARE"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TatamiQueue {
    pub tatami_id: i64,
    pub tatami_number: i32,
    pub current_match: Option<MarshallingMatchItem>,
    pub next_match: Option<MarshallingMatchItem>,
    pub upcoming_matches: Vec<MarshallingMatchItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UrgentCall {
    pub id: String,
    pub tatami_number: i32,
    pub athlete_name: String,
    pub contingent: String,
    pub message: String,
    pub timestamp: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarshallingOverview {
    pub event_name: String,
    pub tatamis: Vec<TatamiQueue>,
    pub active_announcement: Option<UrgentCall>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubmitUrgentCallInput {
    pub tatami_number: i32,
    pub athlete_name: String,
    pub contingent: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResultsBookletEventInfo {
    pub nama_event: String,
    pub tanggal: String,
    pub tempat: String,
    pub nama_organisasi: String,
    pub logo: Option<String>,
    pub alamat: Option<String>,
    pub kontak: Option<String>,
    pub kota: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResultsBookletBeritaAcara {
    pub nomor_surat: String,
    pub hari_tanggal: String,
    pub total_kontingen: i64,
    pub total_perguruan: i64,
    pub total_atlet: i64,
    pub total_partai: i64,
    pub partai_selesai: i64,
    pub catatan_sanksi: String,
    pub status_pelaksanaan: String,
    pub tanggal_pengesahan: String,
    pub kota_pengesahan: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResultsBookletSignatory {
    pub jabatan: String,
    pub peran: String,
    pub nama: String,
    pub gelar: Option<String>,
    pub nomor_lisensi: Option<String>,
    pub instansi: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResultsBookletData {
    pub event_info: ResultsBookletEventInfo,
    pub berita_acara: ResultsBookletBeritaAcara,
    pub signatories: Vec<ResultsBookletSignatory>,
    pub standings_kontingen: Vec<StandingItem>,
    pub standings_perguruan: Vec<StandingItem>,
    pub category_winners: Vec<SummaryBaganItem>,
    pub category_brackets: Vec<TatamiBookletCategory>,
    pub referees: Vec<EnrichedWasit>,
    pub total_gold: i64,
    pub total_silver: i64,
    pub total_bronze: i64,
    pub grand_total: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BobSourceCategory {
    pub bagan_id: i64,
    pub nomor_tanding_id: i64,
    pub nama_bagan: String,
    pub kode_bagan: String,
    pub tipe_tanding: Option<String>,
    pub juara_1_id: Option<i64>,
    pub juara_1_nama: Option<String>,
    pub juara_1_kontingen: Option<String>,
    pub juara_1_perguruan: Option<String>,
    pub is_completed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct CategoryKataHistoryItem {
    pub match_id: i64,
    pub bagan_id: i64,
    pub nama_bagan: Option<String>,
    pub round: Option<i32>,
    pub atlet1_id: Option<i64>,
    pub atlet2_id: Option<i64>,
    pub kata1: Option<String>,
    pub kata2: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateBobBaganInput {
    pub event_id: i64,
    pub nama_bob: String,
    pub source_bagan_ids: Vec<i64>,
    pub shuffle_type: Option<String>, // "kontingen" | "perguruan"
    pub format_type: Option<String>,  // "elimination" | "round_robin"
    /// "1" (Kata) | "2" (Kumite). Defaults from source brackets / name if omitted.
    #[serde(default)]
    pub tipe_tanding: Option<String>,
    /// Inherit VR if enabled on source brackets or requested explicitly.
    #[serde(default)]
    pub has_vr: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BeritaAcaraConfig {
    pub event_id: i64,
    pub nomor_surat: String,
    pub tanggal_pengesahan: String,
    pub catatan_sanksi: String,
    pub signatories: Vec<ResultsBookletSignatory>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BobBaganResult {
    pub nomor_tanding_id: i64,
    pub bagan_id: i64,
    pub athlete_count: usize,
    pub nama_bob: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ResetTournamentSummary {
    pub deleted_bagans: u64,
    pub deleted_matches: u64,
    pub deleted_athletes: u64,
    pub deleted_categories: u64,
    pub deleted_contingents: u64,
    pub deleted_perguruans: u64,
    pub deleted_tatamis: u64,
    pub deleted_timetable_days: u64,
    pub deleted_wasits: u64,
    /// Brackets the web removed as well; `None`: the web was not asked.
    #[serde(default)]
    pub deleted_web_bagans: Option<u64>,
}

// --- KUMITE JUDGE STICK (MOUSE MODE) PERSISTENT LOGS ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StickLogInput {
    #[serde(default)]
    pub event_id: Option<i64>,
    #[serde(default)]
    pub bagan_id: Option<i64>,
    #[serde(default)]
    pub detail_bagan_id: i64,
    #[serde(default)]
    pub tatami_number: i32,
    pub session_id: String,
    pub incident_id: i64,
    /// "match" | "yame" | "hantei" | "check"
    pub mode: String,
    pub match_clock: String,
    pub wall_time: String,
    #[serde(default)]
    pub timer_running: bool,
    /// 1..4
    pub judge: i32,
    /// "aka" | "ao"
    pub side: String,
    /// 1 | 2 | 3
    pub level: i32,
    pub key_char: String,
    pub votes_json: String,
    pub result: String,
    /// "aka" | "ao" | "seri" | "none"
    pub tone: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct StickLogEntry {
    pub id: i64,
    pub event_id: Option<i64>,
    pub bagan_id: Option<i64>,
    pub detail_bagan_id: i64,
    pub tatami_number: i32,
    pub session_id: String,
    pub incident_id: i64,
    pub mode: String,
    pub match_clock: String,
    pub wall_time: String,
    pub timer_running: bool,
    pub judge: i32,
    pub side: String,
    pub level: i32,
    pub key_char: String,
    pub votes_json: String,
    pub result: String,
    pub tone: String,
}
