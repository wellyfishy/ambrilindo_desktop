export type AppMode = 'landing' | 'solo' | 'host' | 'client';

export interface ActiveChannel {
  type: 'tatami' | 'bagan' | 'roster' | 'contingent' | 'perguruan' | 'nomor_tanding' | 'sync' | 'overview' | 'master' | 'summary_juara' | 'summary_bagan' | 'timetable' | 'festival' | 'wasit' | 'cetak';
  id: number | string;
  name: string;
  subtitle?: string;
  /** Pre-applied filter when opening the Atlet channel from Kontingen/Perguruan/Nomor Tanding. */
  filter?: { utusanId?: number; perguruanId?: number; categoryId?: number };
}

export interface NetworkInterfaceInfo {
  name: string;
  ip: string;
  is_default: boolean;
}

export interface IpAvailabilityInfo {
  ip: string;
  name: string;
  status: "available" | "occupied" | "active_event" | "current_host" | string;
  event_name: string | null;
  is_default: boolean;
  is_current_host?: boolean;
}

/** A main laptop found on the network (`find_arena_hosts`). */
export interface FoundHost {
  ip: string;
  url: string;
  device_name: string | null;
  event_id: number | null;
  event_name: string | null;
  pin_required: boolean;
}

export interface NetworkInfo {
  port: number;
  local_ip: string;
  server_url: string;
  qr_svg: string;
  available_ips?: NetworkInterfaceInfo[];
}

export interface EventItem {
  id: number;
  nama_event: string | null;
  kode_event: string | null;
  is_live_sync_enabled: boolean;
  /** Open on the main laptop; only filled for other devices (see `openEvent.ts`). */
  is_open?: boolean;
}

/** Size and progress of an event, shown on the landing page before it is opened. */
export interface EventOverview {
  event_id: number;
  athletes: number;
  contingents: number;
  categories: number;
  tatamis: number;
  bagans: number;
  total_matches: number;
  finished_matches: number;
}

export type DemoEventPreset = "ready" | "raw";

export interface CreateDemoEventResult {
  event: EventItem;
  preset: DemoEventPreset;
  categories: number;
  /** Entries: someone in kata and kumite counts twice. */
  athletes: number;
  /** Different people; missing when an older main laptop made the event. */
  people?: number;
  contingents: number;
  perguruans: number;
  wasits: number;
  bagans: number;
  finished_matches: number;
  timetable_days: number;
}

export interface NomorTandingItem {
  id: number;
  event_id: number | null;
  nama_nomor_tanding: string | null;
  tipe?: string | null;
  is_bob: boolean;
  has_vr: boolean;
  layout_type?: string | null;
}

export interface EnrichedNomorTanding {
  id: number;
  event_id: number | null;
  nama_nomor_tanding: string | null;
  is_bob: boolean;
  has_vr: boolean;
  athlete_count: number;
  bagan_count: number;
  first_bagan_id: number | null;
}

export interface DatabaseSummary {
  db_path: string;
  media_path: string;
  events: EventItem[];
}

export interface TimetableDayOption {
  id: number;
  order: number;
  label: string;
}

/** Brackets played on one tatami on one Jadwal day, in roster order. */
export interface BracketGroup {
  day_id: number;
  day_order: number;
  day_label: string;
  day_date: string | null;
  tatami_id: number;
  tatami_number: number;
  bagan_ids: number[];
}

/** Jadwal days of every bagan (keys: bagan id). */
export interface BaganDaysResult {
  days: TimetableDayOption[];
  bagan_days: Record<string, number[]>;
}

export interface TatamiItem {
  id: number;
  event_id: number | null;
  tatami_number: number | null;
  detail_bagan_id: number | null;
  bagan_id?: number | null;
  nama_bagan?: string | null;
  /** running match details (only while a match runs) */
  urutan?: number | null;
  atlet1_nama?: string | null;
  atlet1_kontingen?: string | null;
  atlet2_nama?: string | null;
  atlet2_kontingen?: string | null;
}

export interface BaganItem {
  id: number;
  event_id: number | null;
  nama_bagan: string | null;
  nomor_tanding_id: number | null;
  tipe_tanding: string | null;
  juara_1_id: number | null;
  juara_2_id: number | null;
  juara_3a_id: number | null;
  juara_3b_id: number | null;
  peringkat_5_id: number | null;
  peringkat_6_id: number | null;
  peringkat_7_id: number | null;
  peringkat_8_id: number | null;
  round_robin: boolean;
  pool: number;
  kode: string | null;
  is_bob: boolean;
  has_vr: boolean;
  layout_type?: string | null;
  bagan_kind?: 'single' | 'pool' | 'final' | 'repechage' | 'round_robin' | 'festival' | 'bob' | string | null;
  pool_index?: number | null;
  total_matches?: number;
  finished_matches?: number;
}

export interface DetailBaganItem {
  id: number;
  bagan_id: number | null;
  round: number | null;
  urutan: number | null;
  atlet1_id: number | null;
  atlet2_id: number | null;
  score1: string | null;
  score2: string | null;
  scorekecil1: string | null;
  scorekecil2: string | null;
  vr1: boolean;
  vr2: boolean;
  kata1: string | null;
  kata2: string | null;
  pemenang: string | null;
  hantei: boolean;
  selesai: boolean;
  team: boolean;
  assigned_tatami_id: number | null;
  kode: string | null;
  atlet1_nama?: string | null;
  atlet1_kontingen?: string | null;
  atlet1_logo?: string | null;
  atlet1_is_priority?: boolean | null;
  atlet2_nama?: string | null;
  atlet2_kontingen?: string | null;
  atlet2_logo?: string | null;
  atlet2_is_priority?: boolean | null;
  nama_bagan?: string | null;
  senshu?: string | null;
  penalties1?: string | null;
  penalties2?: string | null;
  win_reason?: string | null;
  /** Kumite techniques per corner, JSON array of 1 Yuko / 2 Waza-ari / 3 Ippon */
  techniques1?: string | null;
  techniques2?: string | null;
}

export interface AtletItem {
  id: number;
  event_id: number | null;
  nama_atlet: string | null;
  nik: string | null;
  kode_atlet: string | null;
  additional_code: string | null;
  is_priority: boolean;
  perguruan_id: number | null;
  utusan_id: number | null;
  nomor_tanding_id: number | null;
}

export interface EnrichedAtletItem {
  id: number;
  event_id: number | null;
  nama_atlet: string | null;
  nik: string | null;
  kode_atlet: string | null;
  additional_code: string | null;
  is_priority: boolean;
  perguruan_id: number | null;
  perguruan_nama: string | null;
  utusan_id: number | null;
  utusan_nama: string | null;
  utusan_logo: string | null;
  nomor_tanding_id: number | null;
  nomor_tanding_nama: string | null;
  nomor_tanding_tipe: string | null;
  is_bob: boolean | null;
}

export interface AthleteMutationInput {
  id?: number | null;
  event_id: number;
  nama_atlet: string;
  nik?: string | null;
  kode_atlet?: string | null;
  additional_code?: string | null;
  is_priority: boolean;
  perguruan_id?: number | null;
  utusan_id?: number | null;
  nomor_tanding_id?: number | null;
  /** Late entry added from Edit Bagan (placed by hand into a running bracket). */
  allow_late?: boolean;
}

export interface PerguruanItem {
  id: number;
  event_id: number | null;
  nama_perguruan: string | null;
}

export interface UtusanItem {
  id: number;
  event_id: number | null;
  nama_utusan: string | null;
  logo: string | null;
}

export interface EnrichedPerguruanItem {
  id: number;
  event_id: number | null;
  nama_perguruan: string | null;
  athlete_count: number;
}

export interface EnrichedUtusanItem {
  id: number;
  event_id: number | null;
  nama_utusan: string | null;
  logo: string | null;
  athlete_count: number;
}

export interface MonitorOption {
  id: number;
  name: string;
  width: number;
  height: number;
  is_primary: boolean;
  label: string;
}

export interface SyncConfig {
  mode: 'local' | 'production' | 'custom';
  url: string;
  label: string;
}

export interface EventMapping {
  hosted_event_id: number | null;
  hosted_event_name: string | null;
  target_mode: string;
  is_mismatch: boolean;
}

export interface HostedEventOption {
  id: number;
  nama_event: string;
  tanggal_mulai: string | null;
  tanggal_selesai: string | null;
  tempat: string | null;
  status: string | null;
}

export interface PingResult {
  success: boolean;
  status_code: number | null;
  latency_ms: number;
  message: string;
}

/** Missed by the web while live sync was off (nothing was queued then). */
export interface UnsentChanges {
  results: number;
  categories: number;
}

export interface SyncQueueStats {
  total_count: number;
  failed_count: number;
  pending_count: number;
  synced_count: number;
}

export interface SyncQueueEntry {
  id: number;
  event_id: number | null;
  endpoint: string;
  payload: string;
  status: string;
  retry_count: number;
  last_error: string | null;
  created_at: string | null;
  updated_at: string | null;
  kode_realtime: string | null;
  ring: number | null;
  round: number | null;
  urutan: number | null;
  score: string | null;
  winner: string | null;
}

export interface PullResult {
  success: boolean;
  message: string;
  created_count: number;
  updated_count: number;
  logo_count: number;
}

export interface DrawingCategoryInfo {
  id: number;
  event_id: number;
  nama_nomor_tanding: string;
  athlete_count: number;
  bagan_count: number;
  has_vr: boolean;
  is_kumite: boolean;
  is_beregu: boolean;
  /** Registered after the drawing: in the category but not in its bagan. */
  athletes_not_in_bagan?: number;
  /** Finished bouts; such a category cannot be redrawn. */
  finished_matches?: number;
}

/** One athlete of a category in the manual drawing pool (`get_manual_drawing_athletes`). */
export interface ManualDrawingAthlete {
  id: number;
  nama_atlet: string | null;
  is_priority: boolean;
  utusan_id: number | null;
  utusan_nama: string | null;
  perguruan_id: number | null;
  perguruan_nama: string | null;
}

export interface ManualSlotInput {
  atlet_id: number;
  /** Round-1 bout, 1..8 */
  match_num: number;
  /** 1 = top (atlet1), 2 = bottom (atlet2) */
  position: number;
  /** Pool 1..4 (A..D); omitted = 1 */
  pool?: number;
}

export interface ManualPreviewMatch {
  /** Pool 1..4 (A..D) */
  pool: number;
  round: number;
  urutan: number;
  atlet1_id: number | null;
  atlet2_id: number | null;
}

export interface ManualBracketPreview {
  matches: ManualPreviewMatch[];
  collisions: number;
}

export interface DrawingSummary {
  categories_processed: number;
  bagans_created: number;
  total_matches: number;
  total_collisions: number;
}

export interface SaveMatchInput {
  match_id: number;
  bagan_id: number;
  score1: string | null;
  score2: string | null;
  scorekecil1?: string | null;
  scorekecil2?: string | null;
  pemenang: string | null;
  kata1?: string | null;
  kata2?: string | null;
  vr1: boolean;
  vr2: boolean;
  hantei: boolean;
  selesai: boolean;
  /** Kata: 5 or 7 judges' scores per side as a JSON array string; omit to keep the stored value */
  juri_scores1?: string | null;
  juri_scores2?: string | null;
  /** WKF Kumite persisted metadata */
  senshu?: string | null;
  penalties1?: string | null;
  penalties2?: string | null;
  win_reason?: string | null;
  techniques1?: string | null;
  techniques2?: string | null;
}

export interface UpdateMatchAthletesInput {
  match_id: number;
  atlet1_id: number | null;
  atlet2_id: number | null;
}

export interface PodiumAthlete {
  id: number;
  name: string;
  contingent: string;
  logo: string | null;
  is_priority: boolean;
}

export interface BaganPodium {
  j1: PodiumAthlete | null;
  j2: PodiumAthlete | null;
  j3a: PodiumAthlete | null;
  j3b: PodiumAthlete | null;
}

export interface SummaryWinnerAthlete {
  juara: string; // "1", "2", "3a", "3b"
  nama_atlet: string;
  utusan_nama: string;
  perguruan_nama: string;
  bagan_nama: string;
  bagan_kode: string | null;
  is_counted: boolean;
  keterangan: string | null;
}

export interface StandingItem {
  id: number;
  rank: number;
  nama: string;
  logo: string | null;
  gold: number;
  silver: number;
  bronze: number;
  total: number;
  uncounted_gold: number;
  winners: SummaryWinnerAthlete[];
}

export interface SummaryJuaraResult {
  event_name: string;
  utusan_standings: StandingItem[];
  perguruan_standings: StandingItem[];
  total_gold: number;
  total_silver: number;
  total_bronze: number;
  total_uncounted: number;
}

export interface SummaryBaganWinner {
  juara: string; // "1", "2", "3a", "3b"
  athlete_id: number;
  nama_atlet: string;
  perguruan_nama: string;
  utusan_nama: string;
  logo: string | null;
  is_uncounted: boolean;
  /** Team entries (beregu): member names when known */
  members?: string[];
}

export interface SummaryBaganItem {
  id: number;
  kode: string;
  nama_bagan: string;
  tipe_tanding: string; // "1" = Kata, "2" = Kumite
  is_selesai: boolean;
  winners: SummaryBaganWinner[];
}

export interface SummaryBaganResult {
  event_name: string;
  total_bagans: number;
  completed_bagans: number;
  total_gold: number;
  total_silver: number;
  total_bronze: number;
  bagans: SummaryBaganItem[];
}

export interface TimetableDay {
  id: number;
  event_id: number;
  order: number;
  tanggal: string | null;
}

export interface TimetableRow {
  id: number;
  day_id: number | null;
  order: number;
  row_type: 'slot' | 'label';
  time_label: string;
  label_text: string;
}

export interface TimetableCell {
  id: number;
  row_id: number;
  tatami_id: number;
  nomor_tanding_id: number | null;
  custom_text: string;
  part?: SplitPart | null;
}

export interface EnrichedTimetableCell {
  id: number;
  row_id: number;
  tatami_id: number;
  tatami_number: number;
  nomor_tanding_id: number | null;
  nomor_tanding_nama: string | null;
  custom_text: string;
  atlet_count: number;
  matches: number;
  discipline: 'kata' | 'kumite';
  est_duration_minutes: number;
  progress_status: 'belum_disentuh' | 'running' | 'selesai' | 'festival' | 'break';
  progress_pct: number;
  finished_matches: number;
  remaining_matches: number;
  is_festival: boolean;
  is_break: boolean;
  /** Part of a category split over tatamis; null/absent = the whole category. */
  part?: SplitPart | null;
}

/** "top"/"bottom" = pool atas/bawah, "final" = the final; "*_final" = a half plus the final. */
export type SplitPart = "top" | "bottom" | "final" | "top_final" | "bottom_final";

export interface AthleteConflictDetail {
  athlete_name: string;
  tatami1_number: number;
  category1_id: number;
  category1_name: string;
  tatami2_number: number;
  category2_id: number;
  category2_name: string;
}

export interface EnrichedTimetableRow {
  id: number;
  day_id: number;
  order: number;
  row_type: 'slot' | 'label';
  time_label: string;
  label_text: string;
  cells: EnrichedTimetableCell[];
  conflicts: AthleteConflictDetail[];
}

export interface EnrichedTimetableDay {
  id: number;
  event_id: number;
  order: number;
  tanggal: string | null;
  label: string;
  rows: EnrichedTimetableRow[];
}

export interface TimetableCategoryOption {
  id: number;
  nama: string;
  age_group: string;
  atlet_count: number;
  matches: number;
  discipline: 'kata' | 'kumite';
  est_duration_minutes: number;
  is_festival: boolean;
  progress_status: 'belum_disentuh' | 'running' | 'selesai';
  progress_pct: number;
  is_assigned: boolean;
  assigned_tatami: number | null;
  assigned_day_order: number | null;
  /** The category as the roster engine sees it; filled in by roster_adapter.ts. */
  roster_class?: import("./roster_scheduler").RawClassInput;
  /** Festival classes played together as this one, itself first. */
  merged_names?: string[];
  /** Name of the merge as the festival roster shows it. */
  merged_title?: string;
}

export interface TatamiLiveStatus {
  tatami_id: number;
  tatami_number: number;
  is_running: boolean;
  category_name: string | null;
  round: number | null;
  urutan: number | null;
  atlet1_name: string | null;
  atlet2_name: string | null;
}

export interface KopSurat {
  id: number;
  event_id: number;
  logo: string | null;
  nama_organisasi: string;
  alamat: string;
  kontak: string;
}

export interface TimetableProgressSummary {
  total_matches: number;
  finished_matches: number;
  remaining_matches: number;
  running_categories_count: number;
  finished_categories_count: number;
  unstarted_categories_count: number;
  total_categories_count: number;
  overall_pct: number;
  total_conflicts: number;
  tatamis_live: TatamiLiveStatus[];
}

export interface TimetableEditorData {
  event_id: number;
  event_name: string;
  tatamis: TatamiItem[];
  days: EnrichedTimetableDay[];
  categories: TimetableCategoryOption[];
  summary: TimetableProgressSummary;
  kop_surat: KopSurat | null;
  nt_athletes?: Record<number, string[]>;
  /** Roster-format festival: one FESTIVAL session per tatami instead of festival categories. */
  festival_session?: FestivalSessionTatami[] | null;
}

export interface FestivalSessionTatami {
  tatami_id: number;
  tatami_number: number;
  categories: number;
  athletes: number;
  matches: number;
  est_minutes: number;
  /** Categories in playing order; a mixed group is listed as the categories it was made from. */
  category_list?: { nama: string; athletes: number }[];
}

export interface SaveTimetableCellInput {
  tatami_id: number;
  nomor_tanding_id: number | null;
  custom_text: string;
  part?: SplitPart | null;
}

export interface SaveTimetableRowInput {
  id: number | null;
  order: number;
  row_type: 'slot' | 'label';
  time_label: string;
  label_text: string;
  cells: SaveTimetableCellInput[];
}

export interface SaveTimetableDayInput {
  day_id: number;
  tanggal: string | null;
  rows: SaveTimetableRowInput[];
}

export interface SaveTimetablePayload {
  days: SaveTimetableDayInput[];
}

export interface TatamiBookletCategory {
  match_seq: number;
  category_id: number;
  category_name: string;
  discipline: string;
  matches_count: number;
  athletes_count: number;
  bagan_id: number | null;
  bagan_kode: string | null;
  bagan_nama: string | null;
  tipe_tanding: string | null;
  winners: SummaryBaganWinner[];
  matches: DetailBaganItem[];
  /** 0 = final bagan, 1 = single, 2/4 = pool; festival = group count. */
  bagan_pool?: number | null;
  bagan_layout_type?: string | null;
  part?: SplitPart | null;
}

export interface TatamiBookletData {
  event_id: number;
  event_name: string;
  venue?: string | null;
  kop_surat: KopSurat | null;
  tatami_id: number;
  tatami_number: number;
  day_id: number;
  day_order: number;
  day_label: string;
  day_date: string | null;
  unscheduled_list: string[];
  ordered_categories: TatamiBookletCategory[];
}

// --- FESTIVAL ROSTER TYPES ---

export interface FestivalAthlete {
  id: number;
  nama: string;
  perguruan: string;
  utusan: string;
  jenis_kelamin: string;
}

export interface FestivalMatch {
  match_num: number;
  aka: FestivalAthlete;
  ao: FestivalAthlete | null;
  is_clash: boolean;
}

export interface FestivalCategory {
  id: number;
  nama: string;
  display_name: string;
  discipline: "kata" | "kumite";
  tatami_id: number;
  matches: FestivalMatch[];
  atlet_count: number;
  match_count: number;
  /** Categories merged into this one by a mix group (primary first); empty when not mixed. */
  mixed_from: FestivalMixMember[];
}

export interface FestivalMixMember {
  id: number;
  nama: string;
  atlet_count: number;
}

export interface FestivalTatamiSection {
  tatami_id: number;
  tatami_number: number;
  categories: FestivalCategory[];
  total_athletes: number;
  total_matches: number;
}

export interface FestivalRosterData {
  event_id: number;
  event_name: string;
  tatamis: TatamiItem[];
  sections: FestivalTatamiSection[];
  total_categories: number;
  total_athletes: number;
  total_matches: number;
  total_clashes: number;
  kop_surat?: KopSurat | null;
  /** The categories of each tatami are in the order somebody chose, not by kata/kumite and age. */
  manual_order?: boolean;
}

export interface FestivalMixGroup {
  primary_category_id: number;
  secondary_category_ids: number[];
  bagan_name: string;
}

export interface FestivalRosterState {
  tatami_assignments: Record<string, number[]>;
  athlete_pairings: Record<string, number[]>;
  mix_groups?: FestivalMixGroup[];
  format?: FestivalFormat | null;
  /** true: keep `tatami_assignments` in this order. Left out: as it was. */
  manual_order?: boolean;
}

export type FestivalFormat = "roster" | "bagan";

/** Festival format of an event and what switching to "roster" would delete. */
export interface FestivalFormatInfo {
  format: FestivalFormat;
  festival_bagan_count: number;
  finished_match_count: number;
}

export interface FestivalBookletCategory {
  category_id: number;
  category_name: string;
  discipline: string;
  tatami_id: number;
  tatami_number: number;
  bagan_id: number | null;
  bagan_kode: string | null;
  bagan_nama: string | null;
  pool: number;
  tipe_tanding: string | null;
  athletes_count: number;
  matches: DetailBaganItem[];
  layout_type?: string | null;
}

export interface FestivalBookletData {
  event_id: number;
  event_name: string;
  venue?: string | null;
  event_date?: string | null;
  kop_surat?: KopSurat | null;
  tatamis: TatamiItem[];
  selected_tatami_id?: number | null;
  categories: FestivalBookletCategory[];
}




// --- TEAM KUMITE (KUMITE BEREGU) TYPES ---

export interface TeamBoutItem {
  matchup_id: number;
  round: number;
  bout_id: number;
  atlet1_id: number | null;
  atlet1_nama: string | null;
  atlet1_kontingen: string | null;
  atlet2_id: number | null;
  atlet2_nama: string | null;
  atlet2_kontingen: string | null;
  score1: string | null;
  score2: string | null;
  scorekecil1: string | null;
  scorekecil2: string | null;
  pemenang: string | null;
  selesai: boolean;
}

export interface TeamCandidateAthlete {
  id: number;
  nama_atlet: string;
  perguruan_nama: string | null;
  utusan_nama: string | null;
  /** registered in this team category (nomor tanding): a team member */
  same_nomor: boolean;
}

export interface TeamMatchInfo {
  is_team_match: boolean;
  parent_match_id: number;
  active_bout_id: number;
  active_bout_round: number;
  team_aka_name: string;
  team_ao_name: string;
  team_aka_utusan: string;
  team_ao_utusan: string;
  team_aka_logo: string | null;
  team_ao_logo: string | null;
  team_aka_score: number;
  team_ao_score: number;
  team_draw_count: number;
  team_aka_points: number;
  team_ao_points: number;
  bouts: TeamBoutItem[];
  candidate_atlets_aka: TeamCandidateAthlete[];
  candidate_atlets_ao: TeamCandidateAthlete[];
  is_finished: boolean;
  winner_team: string | null;
}

export interface AssignBoutAthletesInput {
  bout_id: number;
  aka_atlet_id?: number | null;
  ao_atlet_id?: number | null;
  aka_custom_name?: string | null;
  ao_custom_name?: string | null;
}

export interface RepechageInfo {
  main_bagan_id: number;
  is_finalists_ready: boolean;
  finalist1_id?: number | null;
  finalist1_name?: string | null;
  finalist2_id?: number | null;
  finalist2_name?: string | null;
  pool_a_losers: string[];
  pool_b_losers: string[];
  repechage_bagan_id?: number | null;
  repechage_bagan_name?: string | null;
  can_generate: boolean;
  /** a repechage bout is finished: no regenerating */
  repechage_started?: boolean;
  /** why it cannot be generated yet */
  blocked_reason?: string | null;
}

export interface RepechageResult {
  repechage_bagan_id: number;
  nama_bagan: string;
  matches_created: number;
  pool_a_count: number;
  pool_b_count: number;
  message: string;
}

// --- ROUND ROBIN TOURNAMENT TYPES ---

export interface RoundRobinAthleteStanding {
  athlete_id: number;
  athlete_name: string;
  utusan_name: string;
  perguruan_name: string;
  logo: string | null;
  played: number;
  won: number;
  lost: number;
  drawn: number;
  points_for: number;
  points_against: number;
  points_diff: number;
  standings_points: number;
  rank: number;
  head_to_head: number;
  yuko_for: number;
  waza_for: number;
  ippon_for: number;
  yuko_against: number;
  waza_against: number;
  ippon_against: number;
  /** Finished bouts whose techniques were recorded; below `played`, the counts are partial */
  technique_bouts: number;
  /** Belt of each bout in playing order */
  belt_sequence: ("AKA" | "AO")[];
  belt_changes: number;
  /** Same number = equal on every ranking rule */
  tie_group: number | null;
  tie_decided: boolean;
}

export interface RoundRobinMatrixCell {
  match_id: number | null;
  round: number;
  urutan: number;
  row_athlete_id: number;
  col_athlete_id: number;
  is_self: boolean;
  is_finished: boolean;
  winner_id: number | null;
  row_score: string | null;
  col_score: string | null;
  row_result: string | null;
  row_points: number | null;
  row_belt: "AKA" | "AO" | null;
  bout_number: number;
  assigned_tatami_id: number | null;
}

export interface RoundRobinData {
  bagan_id: number;
  nama_bagan: string;
  nomor_tanding_id: number | null;
  nomor_tanding_name: string | null;
  athletes: EnrichedAtletItem[];
  standings: RoundRobinAthleteStanding[];
  matrix_rows: RoundRobinMatrixCell[][];
  total_matches: number;
  finished_matches: number;
  is_completed: boolean;
  needs_tiebreak: boolean;
  is_kata: boolean;
  total_rounds: number;
  podium: BaganPodium;
}

export interface WasitItem {
  id: number;
  event_id: number;
  nama_wasit: string;
  perguruan_id: number | null;
  nama_perguruan: string | null;
  kab_kota: string | null;
  lisensi: string | null;
  no_lisensi: string | null;
  is_active: boolean;
  assigned_tatami_id: number | null;
  assigned_tatami_number: number | null;
  assigned_posisi: string | null;
  /** media path of the photo (webp) */
  foto?: string | null;
  keterangan?: string | null;
}

export interface WasitTatamiAssignment {
  id: number;
  event_id: number;
  tatami_id: number;
  tatami_number: number | null;
  wasit_id: number;
  nama_wasit: string;
  lisensi: string | null;
  no_lisensi: string | null;
  perguruan_id: number | null;
  nama_perguruan: string | null;
  kab_kota: string | null;
  posisi: string;
  assigned_at: string | null;
  foto?: string | null;
}

export interface WasitConflict {
  wasit_id: number;
  nama_wasit: string;
  posisi: string;
  conflict_type: 'perguruan' | 'kontingen_daerah';
  reason: string;
  detail_bagan_id: number | null;
  match_kode: string | null;
  athlete_side: 'AKA' | 'AO';
  athlete_name: string;
  conflicting_value: string;
}

export interface TatamiPanelOverview {
  tatami_id: number;
  tatami_number: number;
  active_match: DetailBaganItem | null;
  category_name: string | null;
  assignments: WasitTatamiAssignment[];
  conflicts: WasitConflict[];
}

export interface SaveWasitPayload {
  id?: number | null;
  event_id: number;
  nama_wasit: string;
  perguruan_id?: number | null;
  kab_kota?: string | null;
  lisensi?: string | null;
  no_lisensi?: string | null;
  is_active: boolean;
  keterangan?: string | null;
}

export interface WasitImportRow {
  nama: string;
  perguruan: string | null;
  kab_kota: string | null;
  lisensi: string | null;
  no_lisensi: string | null;
  keterangan: string | null;
  /** "baru" | "ubah" | "sama" | "duplikat" */
  action: string;
  existing_id: number | null;
}

export interface WasitImportPreview {
  rows: WasitImportRow[];
  columns: string[];
  sheet: string | null;
}

export interface WasitImportSummary {
  created: number;
  updated: number;
  unchanged: number;
  perguruan_created: number;
}

export interface BoutWasit {
  wasit_id: number;
  posisi: string;
  nama_wasit: string;
  perguruan_id: number | null;
  nama_perguruan: string | null;
  kab_kota: string | null;
  lisensi: string | null;
  foto: string | null;
}

export interface BoutPanel {
  match_id: number;
  event_id: number;
  tatami_id: number | null;
  tatami_number: number;
  category: string | null;
  /** per-bout panel, used when `custom` (may be empty: seats cleared for this bout) */
  bout: BoutWasit[];
  /** the bout has its own panel instead of the tatami team */
  custom: boolean;
  /** judges of this bout (kumite 2/4, kata 3/5/7); null = tatami default */
  judges: number | null;
  tatami_kumite_judges: number | null;
  tatami_kata_judges: number | null;
  team: WasitTatamiAssignment[];
  aka_perguruan: string | null;
  aka_utusan: string | null;
  ao_perguruan: string | null;
  ao_utusan: string | null;
  /** bout to copy officials from ("Pakai wasit partai sebelumnya") */
  prev_match_id: number | null;
  prev_label: string | null;
  /** approval of the officials */
  status: BoutStatus;
  /** why the chief referee rejected it (until submitted again) */
  reject_note: string | null;
  require_chief_approval: boolean;
  aka_nama: string | null;
  ao_nama: string | null;
  round: number | null;
  urutan: number | null;
  /** the chief referee changed the submitted officials (and approved them) */
  revised_note: string | null;
  revised_at: string | null;
  /** version of the seats; sent back with a save so an edit from another device is not overwritten */
  rev: number;
}

/** A referee seated in a bout running (aktif) or queued for the chief referee (antri) on a tatami */
export interface RefereeBusy {
  wasit_id: number;
  tatami_number: number;
  match_id: number;
  urutan: number | null;
  category: string | null;
  kind: "aktif" | "antri";
}

/** draft → submitted (Tatami Manager) → pending (operator wants to start) → approved (chief referee) */
export type BoutStatus = "draft" | "submitted" | "pending" | "approved";

export interface BoutApprovalState {
  required: boolean;
  status: BoutStatus;
  reject_note: string | null;
}

export interface BoutStatusRow {
  match_id: number;
  status: BoutStatus;
  reject_note: string | null;
  /** set while the chief referee's revision stands */
  revised_at: string | null;
  revised_note: string | null;
  /** the Tatami Manager has seen the revision */
  revised_seen: boolean;
}

/** A chief referee revision not yet seen by the Tatami Manager of that tatami */
export interface RevisionNotice {
  match_id: number;
  bagan_id: number | null;
  tatami_number: number | null;
  category: string | null;
  urutan: number | null;
  aka_nama: string | null;
  ao_nama: string | null;
  note: string | null;
  at: string | null;
}

export interface ApprovalQueueItem {
  match_id: number;
  tatami_number: number | null;
  status: BoutStatus;
  status_at: string | null;
  category: string | null;
}

export interface ApprovalLogItem {
  id: number;
  match_id: number;
  tatami_number: number | null;
  action: "approve" | "reject" | "revise";
  note: string | null;
  at: string;
  category: string | null;
  urutan: number | null;
  aka_nama: string | null;
  ao_nama: string | null;
}

export interface ApprovalQueue {
  pending: ApprovalQueueItem[];
  recent: ApprovalLogItem[];
}

export interface AssignWasitPayload {
  event_id: number;
  tatami_id: number;
  wasit_id: number;
  posisi: string;
}

export interface AutoAssignPanelPayload {
  event_id: number;
  tatami_id: number;
  wasit_ids: number[];
}

export interface MarshallingMatchItem {
  match_id: number;
  bagan_id: number | null;
  category_name: string;
  round: number;
  urutan: number;
  kode: string | null;
  atlet1_nama: string;
  atlet1_kontingen: string;
  atlet1_perguruan: string | null;
  atlet2_nama: string;
  atlet2_kontingen: string;
  atlet2_perguruan: string | null;
  status: 'LIVE' | 'CALL_1' | 'CALL_2' | 'PREPARE';
}

export interface TatamiQueue {
  tatami_id: number;
  tatami_number: number;
  current_match: MarshallingMatchItem | null;
  next_match: MarshallingMatchItem | null;
  upcoming_matches: MarshallingMatchItem[];
}

export interface UrgentCall {
  id: string;
  tatami_number: number;
  athlete_name: string;
  contingent: string;
  message: string;
  timestamp: string;
}

export interface MarshallingOverview {
  event_name: string;
  tatamis: TatamiQueue[];
  active_announcement: UrgentCall | null;
}

export interface SubmitUrgentCallPayload {
  tatami_number: number;
  athlete_name: string;
  contingent?: string | null;
  message: string;
}

export interface ResultsBookletEventInfo {
  nama_event: string;
  tanggal: string;
  tempat: string;
  nama_organisasi: string;
  logo: string | null;
  alamat: string | null;
  kontak: string | null;
  kota: string;
}

export interface ResultsBookletBeritaAcara {
  nomor_surat: string;
  hari_tanggal: string;
  total_kontingen: number;
  total_perguruan: number;
  total_atlet: number;
  total_partai: number;
  partai_selesai: number;
  catatan_sanksi: string;
  status_pelaksanaan: string;
  tanggal_pengesahan: string;
  kota_pengesahan: string;
}

export interface ResultsBookletSignatory {
  jabatan: string;
  peran: string;
  nama: string;
  gelar: string | null;
  nomor_lisensi: string | null;
  instansi: string | null;
}

export interface ResultsBookletData {
  event_info: ResultsBookletEventInfo;
  berita_acara: ResultsBookletBeritaAcara;
  signatories: ResultsBookletSignatory[];
  standings_kontingen: StandingItem[];
  standings_perguruan: StandingItem[];
  category_winners: SummaryBaganItem[];
  category_brackets?: TatamiBookletCategory[];
  referees: WasitItem[];
  total_gold: number;
  total_silver: number;
  total_bronze: number;
  grand_total: number;
}

export interface BobSourceCategory {
  bagan_id: number;
  nomor_tanding_id: number;
  nama_bagan: string;
  kode_bagan: string;
  tipe_tanding?: string | null;
  juara_1_id: number | null;
  juara_1_nama: string | null;
  juara_1_kontingen: string | null;
  juara_1_perguruan: string | null;
  is_completed: boolean;
}

export interface CreateBobBaganPayload {
  event_id: number;
  nama_bob: string;
  source_bagan_ids: number[];
  shuffle_type?: 'kontingen' | 'perguruan';
  format_type?: 'elimination' | 'round_robin';
  tipe_tanding?: '1' | '2';
  has_vr?: boolean;
}

export interface BeritaAcaraConfig {
  event_id: number;
  nomor_surat: string;
  tanggal_pengesahan: string;
  catatan_sanksi: string;
  signatories: ResultsBookletSignatory[];
}

export interface BobBaganResult {
  nomor_tanding_id: number;
  bagan_id: number;
  athlete_count: number;
  nama_bob: string;
}






export interface FestivalGroupMatch {
  semi1: DetailBaganItem | null;
  semi2: DetailBaganItem | null;
  final: DetailBaganItem | null;
}

export interface FestivalGroupPodium {
  emas: PodiumAthlete | null;
  perak: PodiumAthlete | null;
  perunggu1: PodiumAthlete | null;
  perunggu2: PodiumAthlete | null;
}

export interface FestivalGroupData {
  groupNum: number;
  matches: FestivalGroupMatch;
  podium: FestivalGroupPodium;
  isCompleted: boolean;
}

// --- KUMITE JUDGE STICK (MOUSE MODE) PERSISTENT LOGS ---

export type StickLogMode = "match" | "yame" | "hantei" | "check";

export interface StickLogInput {
  event_id?: number | null;
  bagan_id?: number | null;
  detail_bagan_id: number;
  tatami_number: number;
  session_id: string;
  incident_id: number;
  mode: StickLogMode;
  match_clock: string;
  wall_time: string;
  timer_running: boolean;
  judge: number;
  side: "aka" | "ao";
  level: 1 | 2 | 3;
  key_char: string;
  votes_json: string;
  result: string;
  tone: "aka" | "ao" | "seri" | "none";
}

export interface StickLogEntry extends StickLogInput {
  id: number;
}
