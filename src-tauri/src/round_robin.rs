//! Round-robin results: standings, technique counts, cross-table and podium.
//!
//! Rules follow the FORKI Kaltim referee commission's round-robin workbook (WKF 2026):
//! win 3, draw with points 1 each, 0-0 draw and loss 0. Athletes level on points are separated
//! by head-to-head (points from the bouts between them), then most points scored, fewest points
//! conceded, most Ippon. Whoever is still level is ordered by the operator, never silently.

use std::cmp::Reverse;
use std::collections::HashMap;

use crate::models::{EnrichedAtlet, EnrichedDetailBagan, RoundRobinAthleteStanding, RoundRobinMatrixCell};

pub struct RoundRobinResult {
    pub standings: Vec<RoundRobinAthleteStanding>,
    pub matrix_rows: Vec<Vec<RoundRobinMatrixCell>>,
    /// An undecided tie sits across a medal place, so the podium cannot be named yet
    pub medal_tie: bool,
}

impl RoundRobinResult {
    /// Juara 1, 2, 3A, 3B; empty while a tie on a medal place is undecided.
    pub fn podium(&self) -> [Option<i64>; 4] {
        if self.medal_tie {
            return [None; 4];
        }
        std::array::from_fn(|i| self.standings.get(i).map(|s| s.athlete_id))
    }
}

fn parse_score(raw: Option<&str>) -> f64 {
    raw.and_then(|s| s.trim().replace(',', ".").parse::<f64>().ok())
        .filter(|v| v.is_finite())
        .unwrap_or(0.0)
}

/// Scores are compared in hundredths, so decimal kata totals never depend on float rounding.
fn hundredths(v: f64) -> i64 {
    (v * 100.0).round() as i64
}

/// Yuko / Waza-ari / Ippon counts of one corner. None when they were not recorded or do not add
/// up to the score (an older bout, or a score corrected afterwards).
fn technique_counts(raw: Option<&str>, score: f64, forfeit: bool) -> Option<[i32; 3]> {
    let list: Vec<i32> = match raw.map(str::trim) {
        Some(s) if !s.is_empty() => serde_json::from_str(s).ok()?,
        _ => Vec::new(),
    };
    let mut counts = [0; 3];
    for v in &list {
        counts[usize::try_from(*v - 1).ok().filter(|i| *i < 3)?] += 1;
    }
    // Older kiken / shikkaku bouts were recorded as 8-0 without any technique
    let matches_score = hundredths(score) == i64::from(list.iter().sum::<i32>()) * 100;
    (matches_score || (forfeit && list.is_empty())).then_some(counts)
}

struct Bout<'a> {
    row: &'a EnrichedDetailBagan,
    aka: i64,
    ao: i64,
    number: i32,
    scores: (f64, f64),
    /// Standings points of (AKA, AO); None until the bout is finished
    points: Option<(i32, i32)>,
}

impl<'a> Bout<'a> {
    fn new(row: &'a EnrichedDetailBagan, number: i32) -> Option<Self> {
        let scores = (parse_score(row.score1.as_deref()), parse_score(row.score2.as_deref()));
        let points = row.selesai.then(|| match row.pemenang.as_deref().map(str::trim) {
            Some("1") => (3, 0),
            Some("2") => (0, 3),
            Some("3") => Self::draw_points(scores),
            _ if hundredths(scores.0) > hundredths(scores.1) => (3, 0),
            _ if hundredths(scores.1) > hundredths(scores.0) => (0, 3),
            _ => Self::draw_points(scores),
        });
        Some(Self { row, aka: row.atlet1_id?, ao: row.atlet2_id?, number, scores, points })
    }

    fn draw_points(scores: (f64, f64)) -> (i32, i32) {
        if scores.0 + scores.1 > 0.0 { (1, 1) } else { (0, 0) }
    }
}

/// `manual_order` holds the athlete ids of ties the operator already ordered, best first.
pub fn compute(
    athletes: &[EnrichedAtlet],
    matches: &[EnrichedDetailBagan],
    manual_order: &[i64],
) -> RoundRobinResult {
    let mut playing_order: Vec<&EnrichedDetailBagan> = matches.iter().filter(|m| !m.team).collect();
    playing_order.sort_by_key(|m| (m.round.unwrap_or(0), m.urutan.unwrap_or(0), m.id));
    let bouts: Vec<Bout> = playing_order
        .into_iter()
        .enumerate()
        .filter_map(|(i, m)| Bout::new(m, i as i32 + 1))
        .collect();

    let mut table: HashMap<i64, RoundRobinAthleteStanding> = athletes
        .iter()
        .map(|a| {
            (
                a.id,
                RoundRobinAthleteStanding {
                    athlete_id: a.id,
                    athlete_name: a.nama_atlet.clone().unwrap_or_default(),
                    utusan_name: a.utusan_nama.clone().unwrap_or_default(),
                    perguruan_name: a.perguruan_nama.clone().unwrap_or_default(),
                    logo: a.utusan_logo.clone(),
                    ..Default::default()
                },
            )
        })
        .collect();
    // Exact (scored, conceded) per athlete: the displayed totals are rounded for kata decimals
    let mut exact: HashMap<i64, (i64, i64)> = HashMap::new();

    for b in &bouts {
        for (id, belt) in [(b.aka, "AKA"), (b.ao, "AO")] {
            if let Some(s) = table.get_mut(&id) {
                if s.belt_sequence.last().is_some_and(|prev| prev != belt) {
                    s.belt_changes += 1;
                }
                s.belt_sequence.push(belt.to_string());
            }
        }

        let Some((aka_points, ao_points)) = b.points else { continue };
        let forfeit = matches!(b.row.win_reason.as_deref(), Some("kiken" | "shikkaku"));
        let techniques = technique_counts(b.row.techniques1.as_deref(), b.scores.0, forfeit)
            .zip(technique_counts(b.row.techniques2.as_deref(), b.scores.1, forfeit));
        let corners = [
            (b.aka, aka_points, ao_points, b.scores.0, b.scores.1, techniques),
            (b.ao, ao_points, aka_points, b.scores.1, b.scores.0, techniques.map(|(aka, ao)| (ao, aka))),
        ];
        for (id, own, other, scored, conceded, tech) in corners {
            let totals = exact.entry(id).or_default();
            totals.0 += hundredths(scored);
            totals.1 += hundredths(conceded);
            let Some(s) = table.get_mut(&id) else { continue };
            s.played += 1;
            s.won += i32::from(own > other);
            s.lost += i32::from(own < other);
            s.drawn += i32::from(own == other);
            s.standings_points += own as f32;
            s.points_for += scored.round() as i32;
            s.points_against += conceded.round() as i32;
            if let Some((own_tech, other_tech)) = tech {
                s.technique_bouts += 1;
                s.yuko_for += own_tech[0];
                s.waza_for += own_tech[1];
                s.ippon_for += own_tech[2];
                s.yuko_against += other_tech[0];
                s.waza_against += other_tech[1];
                s.ippon_against += other_tech[2];
            }
        }
    }

    // Head-to-head: points from the bouts between athletes level on standings points
    let level: HashMap<i64, i32> = table.iter().map(|(id, s)| (*id, s.standings_points as i32)).collect();
    for b in &bouts {
        let Some((aka_points, ao_points)) = b.points else { continue };
        if level.get(&b.aka).is_none() || level.get(&b.aka) != level.get(&b.ao) {
            continue;
        }
        for (id, points) in [(b.aka, aka_points), (b.ao, ao_points)] {
            if let Some(s) = table.get_mut(&id) {
                s.head_to_head += points;
            }
        }
    }

    let rule_key = |s: &RoundRobinAthleteStanding| {
        let (scored, conceded) = exact.get(&s.athlete_id).copied().unwrap_or_default();
        (
            Reverse(s.standings_points as i32),
            Reverse(s.head_to_head),
            Reverse(scored),
            conceded,
            Reverse(s.ippon_for),
        )
    };
    let manual_place = |id: i64| manual_order.iter().position(|m| *m == id);

    let mut standings: Vec<RoundRobinAthleteStanding> = table.into_values().collect();
    standings.sort_by_key(|s| (rule_key(s), manual_place(s.athlete_id).unwrap_or(usize::MAX), s.athlete_id));
    for (i, s) in standings.iter_mut().enumerate() {
        s.points_diff = s.points_for - s.points_against;
        s.rank = i as i32 + 1;
    }

    // Athletes no rule separates form a tie group
    let mut medal_tie = false;
    let mut start = 0;
    let mut group = 0;
    while start < standings.len() {
        let key = rule_key(&standings[start]);
        let mut end = start + 1;
        while end < standings.len() && rule_key(&standings[end]) == key {
            end += 1;
        }
        if end - start > 1 {
            group += 1;
            let decided = standings[start..end].iter().all(|s| manual_place(s.athlete_id).is_some());
            for s in &mut standings[start..end] {
                s.tie_group = Some(group);
                s.tie_decided = decided;
            }
            // Places 1|2, 2|3 and 4|5 carry different medals; 3A and 3B are both bronze
            medal_tie |= !decided && [1, 2, 4].iter().any(|cut| start < *cut && *cut < end);
        }
        start = end;
    }

    let matrix_rows = matrix(&standings, &bouts);
    RoundRobinResult { standings, matrix_rows, medal_tie }
}

fn matrix(standings: &[RoundRobinAthleteStanding], bouts: &[Bout]) -> Vec<Vec<RoundRobinMatrixCell>> {
    let by_pair: HashMap<(i64, i64), &Bout> =
        bouts.iter().flat_map(|b| [((b.aka, b.ao), b), ((b.ao, b.aka), b)]).collect();
    let cell = |row: i64, col: i64| {
        let mut c = RoundRobinMatrixCell {
            row_athlete_id: row,
            col_athlete_id: col,
            is_self: row == col,
            ..Default::default()
        };
        let Some(b) = by_pair.get(&(row, col)) else { return c };
        let row_is_aka = b.aka == row;
        let m = b.row;
        c.match_id = Some(m.id);
        c.round = m.round.unwrap_or(1);
        c.urutan = m.urutan.unwrap_or(1);
        c.bout_number = b.number;
        c.row_belt = Some(if row_is_aka { "AKA" } else { "AO" }.to_string());
        c.is_finished = m.selesai;
        c.assigned_tatami_id = m.assigned_tatami_id;
        (c.row_score, c.col_score) =
            if row_is_aka { (m.score1.clone(), m.score2.clone()) } else { (m.score2.clone(), m.score1.clone()) };
        if let Some((aka, ao)) = b.points {
            let (own, other) = if row_is_aka { (aka, ao) } else { (ao, aka) };
            c.row_points = Some(own);
            let (result, winner) = match own.cmp(&other) {
                std::cmp::Ordering::Greater => ("W", Some(row)),
                std::cmp::Ordering::Less => ("L", Some(col)),
                std::cmp::Ordering::Equal => ("D", None),
            };
            c.row_result = Some(result.to_string());
            c.winner_id = winner;
        }
        c
    };
    standings
        .iter()
        .map(|r| standings.iter().map(|c| cell(r.athlete_id, c.athlete_id)).collect())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::SaveMatchInput;
    use crate::test_support::real_db_copy;
    use serde_json::json;

    /// Sheet "Jadwal & Hasil": (AKA, AO, score AKA, score AO, winner "1" / "2" / "3" draw).
    const WORKBOOK_36: [(i64, i64, i32, i32, &str); 36] = [
        (9, 2, 5, 4, "1"), (3, 8, 7, 6, "1"), (7, 4, 3, 3, "1"), (5, 6, 6, 4, "1"),
        (1, 9, 5, 3, "1"), (7, 2, 2, 2, "3"), (3, 6, 8, 4, "1"), (5, 4, 0, 0, "3"),
        (8, 1, 4, 7, "2"), (9, 7, 6, 4, "1"), (5, 2, 6, 7, "2"), (3, 4, 2, 2, "2"),
        (1, 7, 4, 7, "2"), (6, 8, 8, 5, "1"), (9, 5, 4, 7, "2"), (3, 2, 6, 5, "1"),
        (6, 1, 4, 4, "3"), (7, 5, 2, 4, "2"), (4, 8, 7, 3, "1"), (9, 3, 5, 4, "1"),
        (1, 5, 6, 4, "1"), (4, 6, 8, 0, "1"), (7, 3, 3, 6, "2"), (2, 8, 7, 4, "1"),
        (4, 1, 1, 5, "2"), (5, 3, 6, 6, "3"), (2, 6, 4, 6, "2"), (8, 9, 4, 6, "2"),
        (1, 3, 4, 5, "2"), (2, 4, 7, 0, "1"), (6, 9, 4, 4, "3"), (8, 7, 5, 6, "2"),
        (2, 1, 5, 6, "2"), (4, 9, 7, 8, "2"), (8, 5, 2, 8, "2"), (6, 7, 5, 3, "1"),
    ];

    /// Sheet "Klasemen", best first: (athlete, won, drawn, lost, scored, conceded, points).
    const WORKBOOK_STANDINGS: [(i64, i32, i32, i32, i32, i32, i32); 9] = [
        (3, 5, 1, 2, 44, 35, 16),
        (1, 5, 1, 2, 41, 33, 16),
        (9, 5, 1, 2, 41, 39, 16),
        (5, 4, 2, 2, 41, 31, 13),
        (6, 3, 2, 3, 35, 42, 11),
        (2, 3, 1, 4, 41, 35, 10),
        (7, 3, 1, 4, 30, 35, 10),
        (4, 3, 1, 4, 28, 28, 9),
        (8, 0, 0, 8, 33, 56, 0),
    ];

    fn athletes(n: i64) -> Vec<EnrichedAtlet> {
        (1..=n)
            .map(|id| serde_json::from_value(json!({ "id": id, "nama_atlet": format!("Atlet {id}"), "is_priority": false })).unwrap())
            .collect()
    }

    fn bout(number: i64, aka: i64, ao: i64, s1: i32, s2: i32, winner: &str) -> EnrichedDetailBagan {
        serde_json::from_value(json!({
            "id": number, "bagan_id": 1, "round": number, "urutan": 1, "atlet1_id": aka, "atlet2_id": ao,
            "score1": s1.to_string(), "score2": s2.to_string(), "vr1": false, "vr2": false,
            "pemenang": winner, "hantei": false, "selesai": true, "team": false,
        }))
        .unwrap()
    }

    fn with_techniques(mut m: EnrichedDetailBagan, aka: &str, ao: &str) -> EnrichedDetailBagan {
        m.techniques1 = Some(aka.to_string());
        m.techniques2 = Some(ao.to_string());
        m
    }

    fn order(r: &RoundRobinResult) -> Vec<i64> {
        r.standings.iter().map(|s| s.athlete_id).collect()
    }

    #[test]
    fn kiken_at_0_0_still_gives_the_opponent_the_win() {
        let mut m = bout(1, 1, 2, 0, 0, "2");
        m.win_reason = Some("kiken".to_string());
        let r = compute(&athletes(2), &[m], &[]);
        let got: Vec<_> = r.standings.iter().map(|s| (s.athlete_id, s.won, s.lost, s.drawn, s.standings_points as i32, s.points_for)).collect();
        assert_eq!(got, [(2, 1, 0, 0, 3, 0), (1, 0, 1, 0, 0, 0)]);
    }

    #[test]
    fn workbook_simulation_gives_the_same_standings() {
        let bouts: Vec<_> = WORKBOOK_36
            .iter()
            .enumerate()
            .map(|(i, (a, b, s1, s2, w))| bout(i as i64 + 1, *a, *b, *s1, *s2, w))
            .collect();
        let r = compute(&athletes(9), &bouts, &[]);
        let got: Vec<_> = r
            .standings
            .iter()
            .map(|s| (s.athlete_id, s.won, s.drawn, s.lost, s.points_for, s.points_against, s.standings_points as i32))
            .collect();
        assert_eq!(got, WORKBOOK_STANDINGS);
        assert!(r.standings.iter().all(|s| s.played == 8 && s.points_diff == s.points_for - s.points_against));
        assert_eq!(r.podium(), [Some(3), Some(1), Some(9), Some(5)]);

        // Sheet "Matriks": Atlet 5 (row 4) against Atlet 4 (column 8) is 0 - 0 for 0 points
        let cell = &r.matrix_rows[3][7];
        assert_eq!((cell.row_athlete_id, cell.col_athlete_id), (5, 4));
        assert_eq!((cell.row_result.as_deref(), cell.row_points, cell.bout_number), (Some("D"), Some(0), 8));
        // Atlet 4 beat Atlet 3 by hantei on an equal score
        let cell = &r.matrix_rows[7][0];
        assert_eq!((cell.row_result.as_deref(), cell.row_points, cell.row_belt.as_deref()), (Some("W"), Some(3), Some("AO")));
    }

    /// Head-to-head goes before every score rule: 1 beat 2, but 2 has the far better score.
    #[test]
    fn head_to_head_beats_score_difference() {
        let r = compute(
            &athletes(4),
            &[
                bout(1, 1, 2, 1, 0, "1"),
                bout(2, 1, 3, 0, 8, "2"),
                bout(3, 2, 3, 9, 1, "1"),
                bout(4, 1, 4, 1, 0, "1"),
                bout(5, 2, 4, 9, 1, "1"),
                bout(6, 3, 4, 0, 1, "2"),
            ],
            &[],
        );
        assert_eq!(order(&r)[..2], [1, 2]);
        assert_eq!((r.standings[0].head_to_head, r.standings[1].head_to_head), (3, 0));
        assert!(r.standings[0].points_diff < r.standings[1].points_diff);
    }

    /// In a three-way cycle the most points scored wins, even with a worse difference.
    #[test]
    fn points_scored_goes_before_points_conceded() {
        let bouts = [bout(1, 1, 2, 9, 8, "1"), bout(2, 2, 3, 2, 0, "1"), bout(3, 3, 1, 8, 1, "1")];
        let r = compute(&athletes(3), &bouts, &[]);
        // scored / conceded: 1 = 10/16, 2 = 10/9, 3 = 8/3 (best difference, still last)
        assert_eq!(order(&r), [2, 1, 3]);
        assert!(r.standings.iter().all(|s| s.tie_group.is_none() && s.head_to_head == 3));
    }

    /// Sheet "Matriks Kumite -75 Putra", bout 1.
    #[test]
    fn technique_counts_match_the_workbook() {
        let r = compute(&athletes(7), &[with_techniques(bout(1, 7, 6, 9, 7, "1"), "[1,2,3,3]", "[1,1,2,3]")], &[]);
        let counts = |id: i64| {
            let s = r.standings.iter().find(|s| s.athlete_id == id).unwrap();
            [s.yuko_for, s.waza_for, s.ippon_for, s.yuko_against, s.waza_against, s.ippon_against, s.technique_bouts]
        };
        assert_eq!(counts(7), [1, 1, 2, 2, 1, 1, 1]);
        assert_eq!(counts(6), [2, 1, 1, 1, 1, 2, 1]);
    }

    #[test]
    fn techniques_that_do_not_add_up_are_left_out() {
        assert_eq!(technique_counts(None, 5.0, false), None);
        assert_eq!(technique_counts(Some("[3]"), 5.0, false), None);
        assert_eq!(technique_counts(Some("[4]"), 4.0, false), None);
        assert_eq!(technique_counts(Some("rusak"), 0.0, false), None);
        assert_eq!(technique_counts(None, 0.0, false), Some([0, 0, 0]));
        assert_eq!(technique_counts(Some("[]"), 8.0, true), Some([0, 0, 0]));
    }

    /// Equal on points, head-to-head and scores: Ippon decides, else the operator does.
    #[test]
    fn full_ties_wait_for_the_operator() {
        let cycle = |t: [(&str, &str); 3]| {
            [
                with_techniques(bout(1, 1, 2, 3, 0, "1"), t[0].0, t[0].1),
                with_techniques(bout(2, 2, 3, 3, 0, "1"), t[1].0, t[1].1),
                with_techniques(bout(3, 3, 1, 3, 0, "1"), t[2].0, t[2].1),
            ]
        };
        let r = compute(&athletes(3), &cycle([("[1,2]", "[]"), ("[1,1,1]", "[]"), ("[3]", "[]")]), &[]);
        assert_eq!(r.standings[0].athlete_id, 3, "one Ippon beats none");
        assert!(r.medal_tie, "1 and 2 are still level for silver");

        let level = cycle([("[3]", "[]"), ("[3]", "[]"), ("[3]", "[]")]);
        let r = compute(&athletes(3), &level, &[]);
        assert!(r.medal_tie && r.standings.iter().all(|s| s.tie_group == Some(1) && !s.tie_decided));
        assert_eq!(r.podium(), [None; 4]);

        let r = compute(&athletes(3), &level, &[2, 3, 1]);
        assert_eq!(r.podium(), [Some(2), Some(3), Some(1), None]);
        assert!(!r.medal_tie && r.standings.iter().all(|s| s.tie_decided));
    }

    /// The workbook simulation played through the app: draw a 9-athlete category, save the 36
    /// results (round 5 included), then break the results into a tie and decide it by hand.
    #[tokio::test]
    async fn workbook_simulation_end_to_end() {
        let Some(t) = real_db_copy().await else { return };
        let pool = t.pool();
        let event: i64 = sqlx::query_scalar("SELECT id FROM backend_event ORDER BY id LIMIT 1").fetch_one(&pool).await.unwrap();
        let source: i64 = sqlx::query_scalar("SELECT id FROM backend_nomortanding WHERE event_id = ? AND UPPER(nama_nomor_tanding) LIKE '%KUMITE%' LIMIT 1")
            .bind(event)
            .fetch_one(&pool)
            .await
            .unwrap();
        // An existing category reduced to the 9 athletes of the sheet
        sqlx::query("UPDATE backend_atlet SET nomor_tanding_id = NULL WHERE nomor_tanding_id = ?").bind(source).execute(&pool).await.unwrap();
        sqlx::query("UPDATE backend_detailbagan SET selesai = 0 WHERE bagan_id IN (SELECT id FROM backend_bagan WHERE nomor_tanding_id = ?)")
            .bind(source)
            .execute(&pool)
            .await
            .unwrap();
        let ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM backend_atlet WHERE event_id = ? AND nomor_tanding_id IS NOT NULL ORDER BY id LIMIT 9")
            .bind(event)
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(ids.len(), 9);
        for id in &ids {
            sqlx::query("UPDATE backend_atlet SET nomor_tanding_id = ?, is_priority = 0, additional_code = NULL WHERE id = ?")
                .bind(source)
                .bind(id)
                .execute(&pool)
                .await
                .unwrap();
        }

        let bagan = t.db.create_round_robin_bagan_inner(event, source).await.unwrap();
        let rows = t.db.get_detail_bagan(bagan).await.unwrap();
        assert_eq!(rows.len(), 36, "round 5 is a real round here");
        assert_eq!(rows.iter().filter(|m| m.round == Some(5)).count(), 4);

        let save = |m: &EnrichedDetailBagan, s1: i32, s2: i32, winner: &str, t1: &str, t2: &str| -> SaveMatchInput {
            serde_json::from_value(json!({
                "match_id": m.id, "bagan_id": bagan, "score1": s1.to_string(), "score2": s2.to_string(),
                "scorekecil1": null, "scorekecil2": null, "pemenang": winner, "kata1": null, "kata2": null,
                "vr1": false, "vr2": false, "hantei": false, "selesai": true, "techniques1": t1, "techniques2": t2,
            }))
            .unwrap()
        };
        let number = |id: Option<i64>| ids.iter().position(|x| Some(*x) == id).unwrap() as i64 + 1;
        for m in &rows {
            let (aka, ao) = (number(m.atlet1_id), number(m.atlet2_id));
            let (s1, s2, w) = WORKBOOK_36
                .iter()
                .find_map(|(a, b, x, y, w)| match (*a == aka && *b == ao, *a == ao && *b == aka) {
                    (true, _) => Some((*x, *y, *w)),
                    (_, true) => Some((*y, *x, match *w { "1" => "2", "2" => "1", d => d })),
                    _ => None,
                })
                .unwrap();
            t.db.save_match_result(save(m, s1, s2, w, "", "")).await.unwrap();
        }

        let data = t.db.get_round_robin_data(bagan).await.unwrap();
        assert!(data.is_completed && !data.needs_tiebreak);
        assert_eq!((data.total_matches, data.finished_matches, data.total_rounds), (36, 36, 9));
        let got: Vec<_> = data
            .standings
            .iter()
            .map(|s| (number(Some(s.athlete_id)), s.won, s.drawn, s.lost, s.points_for, s.points_against, s.standings_points as i32))
            .collect();
        assert_eq!(got, WORKBOOK_STANDINGS);
        let podium = || async {
            let p: (Option<i64>, Option<i64>, Option<i64>, Option<i64>) =
                sqlx::query_as("SELECT juara_1_id, juara_2_id, juara_3a_id, juara_3b_id FROM backend_bagan WHERE id = ?")
                    .bind(bagan)
                    .fetch_one(&pool)
                    .await
                    .unwrap();
            [p.0, p.1, p.2, p.3]
        };
        assert_eq!(podium().await.map(|id| number(id)), [3, 1, 9, 5]);

        // A finished bout needs a winner or a hikiwake
        let mut open = save(&rows[0], 1, 1, "1", "", "");
        open.pemenang = None;
        assert!(t.db.save_match_result(open).await.is_err());

        // Every bout 0-0: nine athletes level on everything, so nobody gets a medal yet
        for m in &rows {
            t.db.save_match_result(save(m, 0, 0, "3", "[]", "[]")).await.unwrap();
        }
        let data = t.db.get_round_robin_data(bagan).await.unwrap();
        assert!(data.needs_tiebreak && data.standings.iter().all(|s| s.standings_points == 0.0 && s.drawn == 8));
        assert_eq!(podium().await, [None; 4]);
        assert!(t.db.set_round_robin_tiebreak(bagan, ids[..4].to_vec()).await.is_err(), "only a whole tie group");
        let mut wanted = ids.clone();
        wanted.reverse();
        t.db.set_round_robin_tiebreak(bagan, wanted.clone()).await.unwrap();
        assert_eq!(podium().await, [Some(wanted[0]), Some(wanted[1]), Some(wanted[2]), Some(wanted[3])]);
        // A corrected result drops the decision
        t.db.save_match_result(save(&rows[0], 0, 0, "3", "[]", "[]")).await.unwrap();
        assert_eq!(podium().await, [None; 4]);

        // The stored techniques reach the statistics
        t.db.save_match_result(save(&rows[0], 6, 2, "1", "[1,2,3]", "[2]")).await.unwrap();
        let data = t.db.get_round_robin_data(bagan).await.unwrap();
        let top = &data.standings[0];
        assert_eq!(Some(top.athlete_id), rows[0].atlet1_id);
        assert_eq!((top.yuko_for, top.waza_for, top.ippon_for, top.waza_against, top.technique_bouts), (1, 1, 1, 1, 8));

        // The board names a round-robin round, never a semifinal or final
        let tatami: i64 = sqlx::query_scalar("SELECT MIN(tatami_number) FROM backend_tatami WHERE event_id = ?").bind(event).fetch_one(&pool).await.unwrap();
        for round in [3, 4, 9] {
            let m = rows.iter().find(|m| m.round == Some(round)).unwrap();
            sqlx::query("UPDATE backend_tatami SET detail_bagan_id = ? WHERE event_id = ? AND tatami_number = ?")
                .bind(m.id)
                .bind(event)
                .bind(tatami)
                .execute(&pool)
                .await
                .unwrap();
            let running = t.db.get_tatami_current_match(tatami as i32, Some(event)).await.unwrap().unwrap();
            let live = crate::server::build_live_state_from_match(tatami, &running);
            assert_eq!(live["round"], format!("ROUND ROBIN · BABAK {round}"));
        }
        // An elimination bout still needs a winner
        sqlx::query("UPDATE backend_bagan SET round_robin = 0, bagan_kind = 'single' WHERE id = ?").bind(bagan).execute(&pool).await.unwrap();
        assert!(t.db.save_match_result(save(&rows[0], 2, 2, "3", "[2]", "[2]")).await.is_err());
    }

    /// A kata bout always has a winner.
    #[tokio::test]
    async fn kata_round_robin_refuses_a_draw() {
        let Some(t) = real_db_copy().await else { return };
        let pool = t.pool();
        let (event, a, b): (i64, i64, i64) = sqlx::query_as(
            "SELECT event_id, MIN(id), MAX(id) FROM backend_atlet WHERE event_id IS NOT NULL GROUP BY event_id HAVING COUNT(*) > 1 LIMIT 1",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        let bagan = sqlx::query(
            "INSERT INTO backend_bagan (event_id, nama_bagan, kode, tipe_tanding, pool, is_bob, round_robin, has_vr, bagan_kind)
             VALUES (?, 'KATA (ROUND-ROBIN)', '998', '1', 1, 0, 1, 0, 'round_robin')",
        )
        .bind(event)
        .execute(&pool)
        .await
        .unwrap()
        .last_insert_rowid();
        let id = sqlx::query(
            "INSERT INTO backend_detailbagan (bagan_id, round, urutan, atlet1_id, atlet2_id, vr1, vr2, hantei, selesai, team)
             VALUES (?, 1, 1, ?, ?, 0, 0, 0, 0, 0)",
        )
        .bind(bagan)
        .bind(a)
        .bind(b)
        .execute(&pool)
        .await
        .unwrap()
        .last_insert_rowid();
        let input = |winner: &str| -> SaveMatchInput {
            serde_json::from_value(json!({
                "match_id": id, "bagan_id": bagan, "score1": "3", "score2": "2", "pemenang": winner,
                "vr1": false, "vr2": false, "hantei": false, "selesai": true,
            }))
            .unwrap()
        };
        assert!(t.db.save_match_result(input("3")).await.is_err());
        t.db.save_match_result(input("1")).await.unwrap();
        let data = t.db.get_round_robin_data(bagan).await.unwrap();
        assert!(data.is_kata && data.is_completed);
        assert_eq!(data.podium.j1.map(|p| p.id), Some(a));
    }
}
