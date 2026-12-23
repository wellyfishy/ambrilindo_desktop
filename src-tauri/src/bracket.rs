use std::collections::HashMap;
use rand::seq::SliceRandom;
use rand::Rng;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Quadrant {
    Q1,
    Q2,
    Q3,
    Q4,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Half {
    Top,
    Bottom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SlotPosition {
    Atlet1,
    Atlet2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MatchSlot {
    pub match_num: u32, // 1..=8
    pub position: SlotPosition,
}

pub fn quadrant_of_match(m: u32) -> Quadrant {
    match m {
        1 | 2 => Quadrant::Q1,
        3 | 4 => Quadrant::Q2,
        5 | 6 => Quadrant::Q3,
        7 | 8 => Quadrant::Q4,
        _ => Quadrant::Q1,
    }
}

pub fn half_of_match(m: u32) -> Half {
    match m {
        1..=4 => Half::Top,
        _ => Half::Bottom,
    }
}

pub fn primary_slot(m: u32) -> SlotPosition {
    match m {
        1 | 3 | 5 | 7 => SlotPosition::Atlet1,
        _ => SlotPosition::Atlet2,
    }
}

pub fn secondary_slot(m: u32) -> SlotPosition {
    match m {
        1 | 3 | 5 | 7 => SlotPosition::Atlet2,
        _ => SlotPosition::Atlet1,
    }
}

pub fn quadrant_matches(q: Quadrant) -> (u32, u32) {
    // (outer, inner)
    match q {
        Quadrant::Q1 => (1, 2),
        Quadrant::Q2 => (4, 3),
        Quadrant::Q3 => (5, 6),
        Quadrant::Q4 => (8, 7),
    }
}

/// Tree distance between two bracket slots s1 and s2:
/// 4: Opposite halves (meet in Final)
/// 3: Same half, opposite quadrants (meet in Semifinal)
/// 2: Same quadrant, different matches (meet in Quarterfinal)
/// 1: Same match (Round 1 opponent - maximum collision!)
pub fn slot_distance(s1: &MatchSlot, s2: &MatchSlot) -> u32 {
    if s1.match_num == s2.match_num {
        return 1;
    }
    if quadrant_of_match(s1.match_num) == quadrant_of_match(s2.match_num) {
        return 2;
    }
    if half_of_match(s1.match_num) == half_of_match(s2.match_num) {
        return 3;
    }
    4
}

/// Top-to-bottom position of a round-1 slot in the bracket (0 = very top, 15 = very bottom)
pub fn slot_line(s: &MatchSlot) -> u32 {
    s.match_num.saturating_sub(1) * 2 + if s.position == SlotPosition::Atlet1 { 0 } else { 1 }
}

/// Where seeds go, in order: seed 1 at the very top, seed 2 at the very bottom (they can
/// only meet in the final), seeds 3 and 4 on either side of the middle.
const SEED_LINES: [u32; 4] = [0, 15, 8, 7];
/// Per line away from a seed's place. Above keeping a contingent out of the same quarter
/// (10_000), below never letting a contingent meet in round 1 (1_000_000).
const SEED_LINE_PENALTY: u64 = 40_000;

/// Penalty assigned to distance between two competitors from the same club/contingent
pub fn slot_penalty(s1: &MatchSlot, s2: &MatchSlot) -> u64 {
    match slot_distance(s1, s2) {
        1 => 1_000_000,
        2 => 10_000,
        3 => 100,
        _ => 0,
    }
}

/// Generates balanced slot assignments across halves and quadrants with uniform entropy.
/// Based on legacy generate_balanced_slots in Ambrilindo Local, plus rest time: bouts are
/// played round by round, top to bottom, so an athlete who fights an extra opening bout is put
/// low in their half and their next bout comes as late as possible (BYEs go to the top of each
/// half). Halves still differ by at most one athlete, and who gets which slot stays random.
pub fn generate_balanced_slots(n: usize, rng: &mut impl Rng) -> Vec<MatchSlot> {
    let n = n.min(16);
    let mut slots = Vec::with_capacity(n);

    // 1. Primary slots (at most 8)
    let n_primary = n.min(8);
    // An odd athlete goes to the bottom half: with 5 athletes the only quarterfinal then feeds
    // the second semifinal, not the bout right after it.
    let n_top = n_primary / 2;
    let n_bot = n_primary - n_top;

    let mut q1 = n_top / 2;
    let mut q2 = n_top - q1;
    if q1 != q2 && rng.gen_bool(0.5) {
        std::mem::swap(&mut q1, &mut q2);
    }

    let mut q3 = n_bot / 2;
    let mut q4 = n_bot - q3;
    if q3 != q4 && rng.gen_bool(0.5) {
        std::mem::swap(&mut q3, &mut q4);
    }

    let quadrants = [
        (Quadrant::Q1, q1),
        (Quadrant::Q2, q2),
        (Quadrant::Q3, q3),
        (Quadrant::Q4, q4),
    ];

    for (q, cnt) in quadrants {
        let (outer_m, inner_m) = quadrant_matches(q);
        if cnt == 1 {
            let chosen_m = if rng.gen_bool(0.5) { outer_m } else { inner_m };
            slots.push(MatchSlot {
                match_num: chosen_m,
                position: primary_slot(chosen_m),
            });
        } else if cnt == 2 {
            slots.push(MatchSlot {
                match_num: outer_m,
                position: primary_slot(outer_m),
            });
            slots.push(MatchSlot {
                match_num: inner_m,
                position: primary_slot(inner_m),
            });
        }
    }

    // 2. Secondary slots (when n > 8)
    let n_sec = if n > 8 { n - 8 } else { 0 };
    if n_sec > 0 {
        // Up to 12 athletes: the round-1 bouts go to the lower quarter of each half (bottom half
        // first). From 13 on every quarter has one, their winners already wait 3 bouts or more,
        // so the rest is random and the very bottom slot can keep its BYE for seed 2.
        let rest_first = n_sec <= 4;
        let mut sec_top = n_sec / 2;
        let mut sec_bot = n_sec - sec_top;
        if !rest_first && sec_top != sec_bot && rng.gen_bool(0.5) {
            std::mem::swap(&mut sec_top, &mut sec_bot);
        }

        let mut sq1 = sec_top / 2;
        let mut sq2 = sec_top - sq1;
        if !rest_first && sq1 != sq2 && rng.gen_bool(0.5) {
            std::mem::swap(&mut sq1, &mut sq2);
        }

        let mut sq3 = sec_bot / 2;
        let mut sq4 = sec_bot - sq3;
        if !rest_first && sq3 != sq4 && rng.gen_bool(0.5) {
            std::mem::swap(&mut sq3, &mut sq4);
        }

        let sec_quadrants = [
            (Quadrant::Q1, sq1),
            (Quadrant::Q2, sq2),
            (Quadrant::Q3, sq3),
            (Quadrant::Q4, sq4),
        ];

        for (q, cnt) in sec_quadrants {
            let (outer_m, inner_m) = quadrant_matches(q);
            if cnt == 1 {
                // Prioritize inner matches for preliminary fight so corner seeds retain BYEs
                let chosen_m = if rng.gen_bool(0.75) { inner_m } else { outer_m };
                slots.push(MatchSlot {
                    match_num: chosen_m,
                    position: secondary_slot(chosen_m),
                });
            } else if cnt == 2 {
                slots.push(MatchSlot {
                    match_num: inner_m,
                    position: secondary_slot(inner_m),
                });
                slots.push(MatchSlot {
                    match_num: outer_m,
                    position: secondary_slot(outer_m),
                });
            }
        }
    }

    slots
}

#[derive(Debug, Clone)]
pub struct AthleteInput {
    pub id: i64,
    pub name: String,
    pub is_priority: bool,
    pub group_key: String, // club or contingent identifier
    pub secondary_key: Option<String>, // optional second layer (e.g. perguruan FORKI)
}

#[derive(Debug, Clone, Default)]
pub struct MatchData {
    pub atlet1_id: Option<i64>,
    pub atlet2_id: Option<i64>,
    pub vr1: bool,
    pub vr2: bool,
}

#[derive(Debug, Clone)]
pub struct BracketResult {
    // round -> urutan -> MatchData
    // round 1: 1..=8, round 2: 1..=4, round 3: 1..=2, round 4: 1, round 5: 1
    pub matches: HashMap<u32, HashMap<u32, MatchData>>,
    pub collision_count: usize,
}

/// Distributes athletes across `num_pools` pools such that:
/// 1. Total athlete count in every pool differs by at most 1 (|pool_i| - |pool_j| <= 1).
/// 2. Priority athletes (is_priority=True) are distributed as evenly as possible across pools.
/// 3. Athletes from each delegation/club are split as evenly as possible across all pools.
/// 4. Remainder athletes are assigned to pools with greatest remaining capacity and randomized tie-breaking.
pub fn split_athletes_into_pools(
    athletes: &[AthleteInput],
    num_pools: usize,
) -> Vec<Vec<AthleteInput>> {
    let total_atlets = athletes.len();
    if num_pools <= 1 {
        return vec![athletes.to_vec()];
    }

    let mut rng = rand::thread_rng();
    let base = total_atlets / num_pools;
    let remainder = total_atlets % num_pools;
    let mut target_counts = vec![base; num_pools];

    let mut rem_pools: Vec<usize> = (0..num_pools).collect();
    rem_pools.shuffle(&mut rng);
    for &p in rem_pools.iter().take(remainder) {
        target_counts[p] += 1;
    }

    let priority_atlets: Vec<AthleteInput> = athletes.iter().filter(|a| a.is_priority).cloned().collect();
    let regular_atlets: Vec<AthleteInput> = athletes.iter().filter(|a| !a.is_priority).cloned().collect();

    let mut pools_atlets: Vec<Vec<AthleteInput>> = vec![Vec::new(); num_pools];

    // 1. Distribute priority athletes across pools first
    if !priority_atlets.is_empty() {
        let mut p_delegations: HashMap<String, Vec<AthleteInput>> = HashMap::new();
        for a in priority_atlets {
            p_delegations.entry(a.group_key.clone()).or_default().push(a);
        }

        let mut p_groups: Vec<Vec<AthleteInput>> = p_delegations.into_values().collect();
        p_groups.shuffle(&mut rng);
        p_groups.sort_by_key(|g| std::cmp::Reverse(g.len()));

        for mut p_list in p_groups {
            p_list.shuffle(&mut rng);
            for a in p_list {
                let mut eligible_pools: Vec<usize> = (0..num_pools)
                    .filter(|&p| pools_atlets[p].len() < target_counts[p])
                    .collect();
                if eligible_pools.is_empty() {
                    eligible_pools = (0..num_pools).collect();
                }

                // Sort by deterministic pre-computed total order:
                // fewest priority athletes, fewest same-delegation/perguruan collisions,
                // fewest total athletes, then pre-generated random tiebreak.
                let mut scored: Vec<(usize, usize, usize, u64, usize)> = eligible_pools
                    .into_iter()
                    .map(|p| {
                        let prio = pools_atlets[p].iter().filter(|x| x.is_priority).count();
                        let same_del = pools_atlets[p]
                            .iter()
                            .filter(|x| {
                                (!a.group_key.is_empty() && x.group_key == a.group_key)
                                    || (a.secondary_key.is_some()
                                        && x.secondary_key == a.secondary_key)
                            })
                            .count();
                        let len = pools_atlets[p].len();
                        let tie: u64 = rng.r#gen();
                        (prio, same_del, len, tie, p)
                    })
                    .collect();
                scored.sort_unstable();

                if let Some(&(_, _, _, _, best_p)) = scored.first() {
                    pools_atlets[best_p].push(a);
                }
            }
        }
    }

    // 2. Distribute regular athletes across pools balancing delegations
    if !regular_atlets.is_empty() {
        let mut delegations: HashMap<String, Vec<AthleteInput>> = HashMap::new();
        for a in regular_atlets {
            delegations.entry(a.group_key.clone()).or_default().push(a);
        }

        for list in delegations.values_mut() {
            list.shuffle(&mut rng);
        }

        let mut sorted_groups: Vec<(String, Vec<AthleteInput>)> = delegations.into_iter().collect();
        sorted_groups.sort_by_key(|(_, list)| std::cmp::Reverse(list.len()));

        for (_gid, a_list) in sorted_groups {
            let k = a_list.len();
            let base_give = k / num_pools;

            let mut curr = 0;
            if base_give > 0 {
                for p in 0..num_pools {
                    let space = target_counts[p].saturating_sub(pools_atlets[p].len());
                    let to_add = base_give.min(space);
                    if to_add > 0 {
                        pools_atlets[p].extend(a_list[curr..curr + to_add].iter().cloned());
                        curr += to_add;
                    }
                }
            }

            let remaining_athletes = &a_list[curr..];
            for a in remaining_athletes {
                let mut pool_capacities: Vec<(usize, isize, f64, usize)> = Vec::new();
                for p in 0..num_pools {
                    let cap = target_counts[p] as isize - pools_atlets[p].len() as isize;
                    if cap > 0 {
                        let same_del = pools_atlets[p].iter().filter(|x| (x.group_key == a.group_key && !x.group_key.is_empty()) || (x.secondary_key.is_some() && x.secondary_key == a.secondary_key)).count();
                        pool_capacities.push((same_del, -cap, rng.gen_range(0.0..1.0), p));
                    }
                }

                if !pool_capacities.is_empty() {
                    pool_capacities.sort_by(|x, y| {
                        x.0.cmp(&y.0)
                            .then_with(|| x.1.cmp(&y.1))
                            .then_with(|| x.2.partial_cmp(&y.2).unwrap_or(std::cmp::Ordering::Equal))
                    });
                    let best_p = pool_capacities[0].3;
                    pools_atlets[best_p].push(a.clone());
                } else {
                    let p_min = (0..num_pools).min_by_key(|&p| pools_atlets[p].len()).unwrap_or(0);
                    pools_atlets[p_min].push(a.clone());
                }
            }
        }
    }

    pools_atlets
}

/// Builds the complete 5-round tournament bracket in memory.
/// Replicates legacy build_bracket_in_memory:
/// - 60 Monte Carlo trials searching for optimal anti-collision placement
/// - Priority athletes receive highest BYE levels and opposite half distribution
/// - Subtree-aware automatic BYE advancement across Rounds 1 -> 2 -> 3 -> 4
/// - Pre-seeds Video Review (VR) on Semifinals & Finals
/// All 15 matches of the 16-slot elimination bracket (round 1: 8, 2: 4, 3: 2, 4: final), empty.
/// Round 5 ("Perebutan Juara 3") is intentionally omitted (A4: unused by WKF double-bronze/repechage).
fn empty_matches() -> HashMap<u32, HashMap<u32, MatchData>> {
    let mut matches: HashMap<u32, HashMap<u32, MatchData>> = HashMap::new();
    for r in 1..=4 {
        let max_u = match r {
            1 => 8,
            2 => 4,
            3 => 2,
            _ => 1,
        };
        let mut r_map = HashMap::new();
        for u in 1..=max_u {
            r_map.insert(u, MatchData::default());
        }
        matches.insert(r, r_map);
    }
    matches
}

pub fn build_bracket_in_memory(
    athletes: &[AthleteInput],
    pool: i32,
    has_vr: bool,
) -> BracketResult {
    let mut matches = empty_matches();

    if athletes.is_empty() {
        if has_vr {
            for u in 1..=2 {
                if let Some(m) = matches.get_mut(&3).and_then(|r| r.get_mut(&u)) {
                    m.vr1 = true;
                    m.vr2 = true;
                }
            }
            if let Some(m) = matches.get_mut(&4).and_then(|r| r.get_mut(&1)) {
                m.vr1 = true;
                m.vr2 = true;
            }
            if pool == 0 {
                if let Some(m) = matches.get_mut(&1).and_then(|r| r.get_mut(&1)) {
                    m.vr1 = true;
                    m.vr2 = true;
                }
            }
        }
        return BracketResult {
            matches,
            collision_count: 0,
        };
    }

    let athletes_slice = &athletes[..athletes.len().min(16)];
    let priority_athletes: Vec<AthleteInput> = athletes_slice.iter().filter(|a| a.is_priority).cloned().collect();
    let regular_athletes: Vec<AthleteInput> = athletes_slice.iter().filter(|a| !a.is_priority).cloned().collect();

    let mut rng = rand::thread_rng();
    // More layouts when there are seeds, so the very top / bottom slots are on offer
    let num_trials = if priority_athletes.is_empty() { 60 } else { 160 };
    let mut best_score = u64::MAX;
    let mut best_candidates: Vec<HashMap<i64, MatchSlot>> = Vec::new();

    for _ in 0..num_trials {
        let mut slots = generate_balanced_slots(athletes_slice.len(), &mut rng);
        slots.shuffle(&mut rng);
        let mut available = slots.clone();
        let mut assignment: HashMap<i64, MatchSlot> = HashMap::new();
        let mut placed_by_group: HashMap<String, Vec<MatchSlot>> = HashMap::new();
        let mut placed_priority_slots: Vec<MatchSlot> = Vec::new();
        let mut trial_score: u64 = 0;

        let mut match_counts: HashMap<u32, usize> = HashMap::new();
        for s in &slots {
            *match_counts.entry(s.match_num).or_default() += 1;
        }

        let get_slot_bye_level = |s: &MatchSlot, counts: &HashMap<u32, usize>| -> u32 {
            let m = s.match_num;
            if counts.get(&m).copied().unwrap_or(0) > 1 {
                return 0; // No BYE (Round 1 fight)
            }
            let paired_m = if m % 2 != 0 { m + 1 } else { m - 1 };
            if counts.get(&paired_m).copied().unwrap_or(0) > 0 {
                return 1; // Single BYE (advances to Quarterfinal / Round 2)
            }
            let half = half_of_match(m);
            let opposing_quad_matches: [u32; 8] = [1, 2, 3, 4, 5, 6, 7, 8];
            let opp_count: usize = opposing_quad_matches
                .iter()
                .filter(|&&om| half_of_match(om) == half && quadrant_of_match(om) != quadrant_of_match(m))
                .map(|&om| counts.get(&om).copied().unwrap_or(0))
                .sum();
            if opp_count == 0 {
                3 // Triple BYE (advances to Final / Round 4)
            } else {
                2 // Double BYE (advances to Semifinal / Round 3)
            }
        };

        // 1. Place priority athletes into highest BYE level slots first
        if !priority_athletes.is_empty() {
            let mut shuffled_prio = priority_athletes.clone();
            shuffled_prio.shuffle(&mut rng);

            for (seed_idx, a) in shuffled_prio.into_iter().enumerate() {
                let seed_line = SEED_LINES.get(seed_idx).copied();
                let max_bye = available.iter().map(|s| get_slot_bye_level(s, &match_counts)).max().unwrap_or(0);
                let candidate_slots: Vec<MatchSlot> = available
                    .iter()
                    .filter(|s| get_slot_bye_level(s, &match_counts) == max_bye)
                    .cloned()
                    .collect();

                let mut best_p = u64::MAX;
                let mut candidates: Vec<MatchSlot> = Vec::new();
                for s in &candidate_slots {
                    let p_prio: u64 = placed_priority_slots.iter().map(|prev_s| slot_penalty(s, prev_s)).sum();
                    let empty_group = Vec::new();
                    let group_prev = placed_by_group.get(&a.group_key).unwrap_or(&empty_group);
                    let p_del: u64 = group_prev.iter().map(|prev_s| slot_penalty(s, prev_s)).sum();
                    let p_sec: u64 = if let Some(sec) = &a.secondary_key { placed_by_group.get(sec).unwrap_or(&empty_group).iter().map(|prev_s| slot_penalty(s, prev_s)).sum() } else { 0 };
                    // Seeds as far apart as possible: very top, very bottom, then the middle
                    let p_line: u64 = seed_line.map_or(0, |t| (slot_line(s).abs_diff(t) as u64) * SEED_LINE_PENALTY);
                    let p = 2 * p_prio + p_del + (p_sec / 2) + p_line;
                    if p < best_p {
                        best_p = p;
                        candidates = vec![*s];
                    } else if p == best_p {
                        candidates.push(*s);
                    }
                }

                if candidates.is_empty() {
                    candidates = available.clone();
                    best_p = 0;
                }

                let Some(&chosen) = candidates.choose(&mut rng) else {
                    continue;
                };
                if let Some(pos) = available.iter().position(|x| *x == chosen) {
                    available.remove(pos);
                }
                assignment.insert(a.id, chosen);
                placed_priority_slots.push(chosen);
                placed_by_group.entry(a.group_key.clone()).or_default().push(chosen);
                if let Some(sec) = &a.secondary_key { placed_by_group.entry(sec.clone()).or_default().push(chosen); }
                trial_score = trial_score.saturating_add(best_p);
                if max_bye == 0 {
                    trial_score = trial_score.saturating_add(500_000);
                }
            }
        }

        // 2. Place regular athletes balancing delegations
        if !regular_athletes.is_empty() {
            let mut reg_delegations: HashMap<String, Vec<AthleteInput>> = HashMap::new();
            for a in regular_athletes.clone() {
                reg_delegations.entry(a.group_key.clone()).or_default().push(a);
            }

            let mut groups: Vec<(String, Vec<AthleteInput>)> = reg_delegations.into_iter().collect();
            groups.shuffle(&mut rng);
            groups.sort_by_key(|(_, list)| std::cmp::Reverse(list.len()));

            for (gid, a_list) in groups {
                let mut shuffled_a = a_list;
                shuffled_a.shuffle(&mut rng);

                for a in shuffled_a {
                    let mut best_p = u64::MAX;
                    let mut candidates: Vec<MatchSlot> = Vec::new();

                    for s in &available {
                        let empty_group = Vec::new();
                        let group_prev = placed_by_group.get(&gid).unwrap_or(&empty_group);
                        let p_pri: u64 = group_prev.iter().map(|prev_s| slot_penalty(s, prev_s)).sum();
                        let p_sec: u64 = if let Some(sec) = &a.secondary_key { placed_by_group.get(sec).unwrap_or(&empty_group).iter().map(|prev_s| slot_penalty(s, prev_s)).sum() } else { 0 };
                        let p = p_pri + (p_sec / 2);
                        if p < best_p {
                            best_p = p;
                            candidates = vec![*s];
                        } else if p == best_p {
                            candidates.push(*s);
                        }
                    }

                    if candidates.is_empty() {
                        candidates = available.clone();
                        best_p = 0;
                    }

                    let Some(&chosen) = candidates.choose(&mut rng) else {
                    continue;
                };
                    if let Some(pos) = available.iter().position(|x| *x == chosen) {
                        available.remove(pos);
                    }
                    assignment.insert(a.id, chosen);
                    placed_by_group.entry(gid.clone()).or_default().push(chosen);
                    if let Some(sec) = &a.secondary_key { placed_by_group.entry(sec.clone()).or_default().push(chosen); }
                    trial_score = trial_score.saturating_add(best_p);
                }
            }
        }

        if trial_score < best_score {
            best_score = trial_score;
            best_candidates = vec![assignment];
        } else if trial_score == best_score {
            best_candidates.push(assignment);
        }
    }

    let best_assignment = best_candidates.choose(&mut rng).cloned().unwrap_or_default();

    build_bracket_from_assignment(athletes_slice, &best_assignment, has_vr)
}

/// Bouts (numbered 1–15: round 1 = 1–8, quarterfinal = 9–12, semifinal = 13–14,
/// final = 15) that can never be played: one side gets nobody while the other side
/// still has a bout to win first. Its winner would wait forever for an opponent.
/// A side with a single athlete is fine: that athlete is advanced by BYE at drawing time.
/// `r1_counts[m]` = athletes placed in round-1 bout m+1 (0, 1 or 2).
pub fn unreachable_bouts(r1_counts: &[usize; 8]) -> Vec<u32> {
    let mut dead = Vec::new();
    let mut level: Vec<usize> = r1_counts.to_vec();
    let mut offset = 8u32;
    while level.len() > 1 {
        let next: Vec<usize> = level.chunks(2).map(|p| p[0] + p[1]).collect();
        for (j, pair) in level.chunks(2).enumerate() {
            let (a, b) = (pair[0], pair[1]);
            if (a == 0 && b >= 2) || (b == 0 && a >= 2) {
                dead.push(offset + j as u32 + 1);
            }
        }
        offset += next.len() as u32;
        level = next;
    }
    dead
}

/// Builds the full bracket (BYE advancement, VR flags, round-1 collision count)
/// from a fixed slot assignment. Used by the random drawing and by manual drawing.
pub fn build_bracket_from_assignment(
    athletes: &[AthleteInput],
    assignment: &HashMap<i64, MatchSlot>,
    has_vr: bool,
) -> BracketResult {
    let mut matches = empty_matches();
    let athletes_slice = athletes;
    // Populate Round 1 matches
    let mut initial_round_1: HashMap<(u32, SlotPosition), i64> = HashMap::new();
    let athlete_map: HashMap<i64, &AthleteInput> = athletes_slice.iter().map(|a| (a.id, a)).collect();

    for (&a_id, slot) in assignment {
        if let Some(r1_map) = matches.get_mut(&1) {
            if let Some(match_slot) = r1_map.get_mut(&slot.match_num) {
                match slot.position {
                    SlotPosition::Atlet1 => {
                        match_slot.atlet1_id = Some(a_id);
                        if has_vr {
                            match_slot.vr1 = true;
                        }
                    }
                    SlotPosition::Atlet2 => {
                        match_slot.atlet2_id = Some(a_id);
                        if has_vr {
                            match_slot.vr2 = true;
                        }
                    }
                }
            }
        }
        initial_round_1.insert((slot.match_num, slot.position), a_id);
    }

    // Count Round 1 collisions
    let mut collision_count = 0;
    if let Some(r1_map) = matches.get(&1) {
        for u in 1..=8 {
            if let Some(m) = r1_map.get(&u) {
                if let (Some(id1), Some(id2)) = (m.atlet1_id, m.atlet2_id) {
                    if let (Some(a1), Some(a2)) = (athlete_map.get(&id1), athlete_map.get(&id2)) {
                        if (!a1.group_key.is_empty() && a1.group_key == a2.group_key)
                            || (a1.secondary_key.is_some() && a1.secondary_key == a2.secondary_key)
                        {
                            collision_count += 1;
                        }
                    }
                }
            }
        }
    }

    // Subtree-aware BYE advancement
    let count_initial = |slots_to_check: &[(u32, SlotPosition)]| -> usize {
        slots_to_check.iter().filter(|s| initial_round_1.contains_key(s)).count()
    };

    // Round 1 -> 2
    for u in 1..=8 {
        let target_u = (u + 1) / 2;
        let target_is_atlet1 = u % 2 != 0;

        let m1 = matches.get(&1).and_then(|r| r.get(&u)).cloned().unwrap_or_default();
        if m1.atlet1_id.is_some() && m1.atlet2_id.is_none() {
            let athlete_id = m1.atlet1_id;
            if let Some(r2_map) = matches.get_mut(&2) {
                if let Some(m2) = r2_map.get_mut(&target_u) {
                    if target_is_atlet1 {
                        m2.atlet1_id = athlete_id;
                        if has_vr { m2.vr1 = true; }
                    } else {
                        m2.atlet2_id = athlete_id;
                        if has_vr { m2.vr2 = true; }
                    }
                }
            }
            if let Some(r1_map) = matches.get_mut(&1) {
                if let Some(m1_mut) = r1_map.get_mut(&u) {
                    m1_mut.atlet1_id = None;
                    m1_mut.vr1 = false;
                }
            }
        } else if m1.atlet2_id.is_some() && m1.atlet1_id.is_none() {
            let athlete_id = m1.atlet2_id;
            if let Some(r2_map) = matches.get_mut(&2) {
                if let Some(m2) = r2_map.get_mut(&target_u) {
                    if target_is_atlet1 {
                        m2.atlet1_id = athlete_id;
                        if has_vr { m2.vr1 = true; }
                    } else {
                        m2.atlet2_id = athlete_id;
                        if has_vr { m2.vr2 = true; }
                    }
                }
            }
            if let Some(r1_map) = matches.get_mut(&1) {
                if let Some(m1_mut) = r1_map.get_mut(&u) {
                    m1_mut.atlet2_id = None;
                    m1_mut.vr2 = false;
                }
            }
        }
    }

    // Pre-seed Semi-Finals (Round 3) if has_vr
    if has_vr {
        if let Some(r3_map) = matches.get_mut(&3) {
            for target_u in 1..=2 {
                if let Some(m3) = r3_map.get_mut(&target_u) {
                    m3.vr1 = true;
                    m3.vr2 = true;
                }
            }
        }
    }

    // Round 2 -> 3
    for u in 1..=4 {
        let target_u = (u + 1) / 2;
        let target_is_atlet1 = u % 2 != 0;

        let m2 = matches.get(&2).and_then(|r| r.get(&u)).cloned().unwrap_or_default();

        if let Some(a1_id) = m2.atlet1_id {
            let opposing_slots = [(2 * u, SlotPosition::Atlet1), (2 * u, SlotPosition::Atlet2)];
            if count_initial(&opposing_slots) == 0 {
                if let Some(r3_map) = matches.get_mut(&3) {
                    if let Some(m3) = r3_map.get_mut(&target_u) {
                        if target_is_atlet1 {
                            m3.atlet1_id = Some(a1_id);
                            if has_vr { m3.vr1 = true; }
                        } else {
                            m3.atlet2_id = Some(a1_id);
                            if has_vr { m3.vr2 = true; }
                        }
                    }
                }
                if let Some(r2_map) = matches.get_mut(&2) {
                    if let Some(m2_mut) = r2_map.get_mut(&u) {
                        m2_mut.atlet1_id = None;
                        m2_mut.vr1 = false;
                    }
                }
            }
        }

        if let Some(a2_id) = m2.atlet2_id {
            let opposing_slots = [(2 * u - 1, SlotPosition::Atlet1), (2 * u - 1, SlotPosition::Atlet2)];
            if count_initial(&opposing_slots) == 0 {
                if let Some(r3_map) = matches.get_mut(&3) {
                    if let Some(m3) = r3_map.get_mut(&target_u) {
                        if target_is_atlet1 {
                            m3.atlet1_id = Some(a2_id);
                            if has_vr { m3.vr1 = true; }
                        } else {
                            m3.atlet2_id = Some(a2_id);
                            if has_vr { m3.vr2 = true; }
                        }
                    }
                }
                if let Some(r2_map) = matches.get_mut(&2) {
                    if let Some(m2_mut) = r2_map.get_mut(&u) {
                        m2_mut.atlet2_id = None;
                        m2_mut.vr2 = false;
                    }
                }
            }
        }
    }

    // Pre-seed Finals (Round 4) if has_vr
    if has_vr {
        if let Some(r4_map) = matches.get_mut(&4) {
            if let Some(m4) = r4_map.get_mut(&1) {
                m4.vr1 = true;
                m4.vr2 = true;
            }
        }
    }

    // Round 3 -> 4
    let q_slots = |q: Quadrant| -> Vec<(u32, SlotPosition)> {
        let (outer, inner) = quadrant_matches(q);
        vec![
            (outer, SlotPosition::Atlet1),
            (outer, SlotPosition::Atlet2),
            (inner, SlotPosition::Atlet1),
            (inner, SlotPosition::Atlet2),
        ]
    };

    let r3_opposing: [((u32, SlotPosition), Vec<(u32, SlotPosition)>); 4] = [
        ((1, SlotPosition::Atlet1), q_slots(Quadrant::Q2)),
        ((1, SlotPosition::Atlet2), q_slots(Quadrant::Q1)),
        ((2, SlotPosition::Atlet1), q_slots(Quadrant::Q4)),
        ((2, SlotPosition::Atlet2), q_slots(Quadrant::Q3)),
    ];

    for u in 1..=2 {
        let target_is_atlet1 = u == 1;
        let m3 = matches.get(&3).and_then(|r| r.get(&u)).cloned().unwrap_or_default();

        if let Some(a1_id) = m3.atlet1_id {
            if let Some((_, opp)) = r3_opposing.iter().find(|(k, _)| *k == (u, SlotPosition::Atlet1)) {
                if count_initial(opp) == 0 {
                    if let Some(r4_map) = matches.get_mut(&4) {
                        if let Some(m4) = r4_map.get_mut(&1) {
                            if target_is_atlet1 {
                                m4.atlet1_id = Some(a1_id);
                                if has_vr { m4.vr1 = true; }
                            } else {
                                m4.atlet2_id = Some(a1_id);
                                if has_vr { m4.vr2 = true; }
                            }
                        }
                    }
                    if let Some(r3_map) = matches.get_mut(&3) {
                        if let Some(m3_mut) = r3_map.get_mut(&u) {
                            m3_mut.atlet1_id = None;
                            m3_mut.vr1 = false;
                        }
                    }
                }
            }
        }

        if let Some(a2_id) = m3.atlet2_id {
            if let Some((_, opp)) = r3_opposing.iter().find(|(k, _)| *k == (u, SlotPosition::Atlet2)) {
                if count_initial(opp) == 0 {
                    if let Some(r4_map) = matches.get_mut(&4) {
                        if let Some(m4) = r4_map.get_mut(&1) {
                            if target_is_atlet1 {
                                m4.atlet1_id = Some(a2_id);
                                if has_vr { m4.vr1 = true; }
                            } else {
                                m4.atlet2_id = Some(a2_id);
                                if has_vr { m4.vr2 = true; }
                            }
                        }
                    }
                    if let Some(r3_map) = matches.get_mut(&3) {
                        if let Some(m3_mut) = r3_map.get_mut(&u) {
                            m3_mut.atlet2_id = None;
                            m3_mut.vr2 = false;
                        }
                    }
                }
            }
        }
    }

    BracketResult {
        matches,
        collision_count,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RepechageMatchInput {
    pub round: i32,
    pub urutan: i32, // 1 for Pool A, 2 for Pool B
    pub atlet1_id: Option<i64>,
    pub atlet2_id: Option<i64>,
    pub pool_label: String, // "Pool A" (Bronze 3A) or "Pool B" (Bronze 3B)
    pub is_medal_match: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RepechagePlan {
    pub matches: Vec<RepechageMatchInput>,
    pub direct_bronze_a: Option<i64>,
    pub direct_bronze_b: Option<i64>,
}

/// Generates a standardized WKF repechage plan for two pools (Pool A and Pool B).
/// `pool_a_losers` and `pool_b_losers` are ordered sequentially by round (earliest defeated -> latest/semifinalist defeated).
///
/// In WKF rules:
/// - If K == 0 losers: No repechage for this pool.
/// - If K == 1 loser: That athlete directly receives the Bronze Medal (no match needed).
/// - If K == 2 losers: 1 match (R2 loser vs Semifinalist), winner wins Bronze.
/// - If K >= 3 losers: Cascade matches starting from (R1 loser vs R2 loser), advancing winner to fight next round loser.
pub fn build_wkf_repechage_plan(
    pool_a_losers: &[i64],
    pool_b_losers: &[i64],
) -> RepechagePlan {
    let mut matches = Vec::new();

    // Helper to generate cascade matches for a single pool (urutan: 1 for Pool A, 2 for Pool B)
    fn generate_pool_cascade(
        losers: &[i64],
        urutan: i32,
        pool_label: &str,
    ) -> (Vec<RepechageMatchInput>, Option<i64>) {
        if losers.is_empty() {
            return (Vec::new(), None);
        }
        if losers.len() == 1 {
            return (Vec::new(), Some(losers[0]));
        }

        let mut pool_matches = Vec::new();
        let total_rounds = (losers.len() - 1) as i32;

        // Round 1: first two defeated athletes fight
        pool_matches.push(RepechageMatchInput {
            round: 1,
            urutan,
            atlet1_id: Some(losers[0]),
            atlet2_id: Some(losers[1]),
            pool_label: pool_label.to_string(),
            is_medal_match: total_rounds == 1,
        });

        // Subsequent cascade rounds: winner from previous round faces next defeated athlete
        for r in 2..=total_rounds {
            let next_loser_idx = r as usize;
            pool_matches.push(RepechageMatchInput {
                round: r,
                urutan,
                atlet1_id: None, // Will be filled by the winner of (round: r - 1, urutan)
                atlet2_id: Some(losers[next_loser_idx]),
                pool_label: pool_label.to_string(),
                is_medal_match: r == total_rounds,
            });
        }

        (pool_matches, None)
    }

    let (matches_a, direct_bronze_a) = generate_pool_cascade(pool_a_losers, 1, "Pool A");
    let (matches_b, direct_bronze_b) = generate_pool_cascade(pool_b_losers, 2, "Pool B");

    matches.extend(matches_a);
    matches.extend(matches_b);

    // Sort matches by round ASC, urutan ASC
    matches.sort_by_key(|m| (m.round, m.urutan));

    RepechagePlan {
        matches,
        direct_bronze_a,
        direct_bronze_b,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RoundRobinMatchSchedule {
    pub round: i32,
    pub urutan: i32,
    pub atlet1_id: i64,
    pub atlet2_id: i64,
}

/// Bout order of the 7-athlete pools in the FORKI Kaltim round-robin workbook, as (AKA, AO)
/// athlete numbers, 3 bouts per round. Kept as is so the app matches the printed sheet.
const ROUND_ROBIN_7: [[(usize, usize); 3]; 7] = [
    [(7, 6), (1, 3), (4, 2)],
    [(7, 3), (4, 6), (1, 5)],
    [(6, 3), (7, 2), (4, 5)],
    [(6, 2), (1, 4), (3, 5)],
    [(6, 1), (7, 5), (3, 2)],
    [(6, 5), (7, 4), (2, 1)],
    [(3, 4), (2, 5), (7, 1)],
];

/// Generates a round-robin schedule: every athlete meets every other athlete once, over N rounds
/// (N odd, one athlete rests per round) or N-1 rounds (N even).
/// Like the workbook, each athlete changes belt at most once, and nobody fights two bouts in a
/// row (from 5 athletes up; with 3 or 4 it cannot be avoided).
pub fn generate_round_robin_schedule(athlete_ids: &[i64]) -> Vec<RoundRobinMatchSchedule> {
    let n = athlete_ids.len();
    if n < 2 {
        return Vec::new();
    }

    let rounds: Vec<Vec<(usize, usize)>> = if n == 7 {
        ROUND_ROBIN_7.iter().map(|r| r.iter().map(|(aka, ao)| (aka - 1, ao - 1)).collect()).collect()
    } else {
        let mut rounds = round_robin_pairs(n);
        assign_round_robin_belts(&mut rounds, n);
        spread_round_robin_bouts(rounds)
    };

    rounds
        .iter()
        .enumerate()
        .flat_map(|(r, bouts)| {
            bouts.iter().enumerate().map(move |(i, (aka, ao))| RoundRobinMatchSchedule {
                round: r as i32 + 1,
                urutan: i as i32 + 1,
                atlet1_id: athlete_ids[*aka],
                atlet2_id: athlete_ids[*ao],
            })
        })
        .collect()
}

/// Circle method: in round r the athletes at equal distance on both sides of r meet. With an even
/// number, the last athlete meets the one who would rest.
fn round_robin_pairs(n: usize) -> Vec<Vec<(usize, usize)>> {
    let m = if n % 2 == 1 { n } else { n - 1 };
    // With 5 athletes only this round order avoids two bouts in a row
    let order: Vec<usize> = if n == 5 { vec![0, 2, 1, 3, 4] } else { (0..m).collect() };
    order
        .into_iter()
        .map(|r| {
            let mut bouts: Vec<(usize, usize)> = (1..=(m - 1) / 2).map(|k| ((r + k) % m, (r + m - k) % m)).collect();
            if n % 2 == 0 {
                bouts.push((r, n - 1));
            }
            bouts
        })
        .collect()
}

/// Orders every pair as (AKA, AO) so no athlete changes belt more than once. Very large pools stop
/// the search early and simply alternate the corners.
fn assign_round_robin_belts(rounds: &mut [Vec<(usize, usize)>], n: usize) {
    #[derive(Clone, Copy, Default)]
    struct Belt {
        last_aka: Option<bool>,
        changed: bool,
    }
    impl Belt {
        /// State after a bout on this belt, or None when it would be a second change.
        fn wear(self, aka: bool) -> Option<Belt> {
            let change = self.last_aka.is_some_and(|last| last != aka);
            (!(change && self.changed)).then_some(Belt { last_aka: Some(aka), changed: self.changed || change })
        }
    }
    fn search(pairs: &[(usize, usize)], belts: &mut [Belt], out: &mut Vec<(usize, usize)>, budget: &mut u32) -> bool {
        let Some(&(a, b)) = pairs.get(out.len()) else { return true };
        if *budget == 0 {
            return false;
        }
        *budget -= 1;
        let mut options: Vec<(usize, usize, Belt, Belt)> = [(a, b), (b, a)]
            .into_iter()
            .filter_map(|(aka, ao)| Some((aka, ao, belts[aka].wear(true)?, belts[ao].wear(false)?)))
            .collect();
        // Keep the current belts first
        options.sort_by_key(|(aka, ao, x, y)| {
            u8::from(x.changed != belts[*aka].changed) + u8::from(y.changed != belts[*ao].changed)
        });
        for (aka, ao, aka_belt, ao_belt) in options {
            let before = (belts[aka], belts[ao]);
            (belts[aka], belts[ao]) = (aka_belt, ao_belt);
            out.push((aka, ao));
            if search(pairs, belts, out, budget) {
                return true;
            }
            out.pop();
            (belts[aka], belts[ao]) = before;
        }
        false
    }

    let pairs: Vec<(usize, usize)> = rounds.iter().flatten().copied().collect();
    let mut out = Vec::with_capacity(pairs.len());
    let found = search(&pairs, &mut vec![Belt::default(); n], &mut out, &mut 300_000);
    for (i, bout) in rounds.iter_mut().flatten().enumerate() {
        if found {
            *bout = out[i];
        } else if i % 2 == 1 {
            *bout = (bout.1, bout.0);
        }
    }
}

/// Picks the first and last bout of each round so as few athletes as possible fight the last bout
/// of one round and the first bout of the next.
fn spread_round_robin_bouts(rounds: Vec<Vec<(usize, usize)>>) -> Vec<Vec<(usize, usize)>> {
    let shared = |a: (usize, usize), b: (usize, usize)| {
        usize::from(a.0 == b.0 || a.0 == b.1) + usize::from(a.1 == b.0 || a.1 == b.1)
    };
    // Best (cost, chosen (first, last) per round) for each possible last bout so far
    let mut best: Vec<(usize, usize, Vec<(usize, usize)>)> = vec![(0, 0, Vec::new())];
    for (r, bouts) in rounds.iter().enumerate() {
        let mut next: Vec<(usize, usize, Vec<(usize, usize)>)> = Vec::new();
        for last in 0..bouts.len() {
            let candidate = (0..bouts.len())
                .filter(|first| bouts.len() == 1 || *first != last)
                .flat_map(|first| best.iter().map(move |b| (first, b)))
                .map(|(first, (cost, prev_last, path))| {
                    let extra = if r == 0 { 0 } else { shared(rounds[r - 1][*prev_last], bouts[first]) };
                    (cost + extra, first, path)
                })
                .min_by_key(|(cost, first, _)| (*cost, *first));
            if let Some((cost, first, path)) = candidate {
                let mut path = path.clone();
                path.push((first, last));
                next.push((cost, last, path));
            }
        }
        best = next;
    }
    let Some((_, _, path)) = best.into_iter().min_by_key(|(cost, last, _)| (*cost, *last)) else { return rounds };
    rounds
        .into_iter()
        .zip(path)
        .map(|(bouts, (first, last))| {
            if bouts.len() == 1 {
                return bouts;
            }
            let middle = (0..bouts.len()).filter(|i| *i != first && *i != last);
            std::iter::once(first).chain(middle).chain(std::iter::once(last)).map(|i| bouts[i]).collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_slot_distance_and_penalties() {
        let s1 = MatchSlot { match_num: 1, position: SlotPosition::Atlet1 };
        let s2 = MatchSlot { match_num: 1, position: SlotPosition::Atlet2 };
        let s3 = MatchSlot { match_num: 2, position: SlotPosition::Atlet1 };
        let s4 = MatchSlot { match_num: 3, position: SlotPosition::Atlet1 };
        let s5 = MatchSlot { match_num: 5, position: SlotPosition::Atlet1 };

        assert_eq!(slot_distance(&s1, &s2), 1);
        assert_eq!(slot_penalty(&s1, &s2), 1_000_000);

        assert_eq!(slot_distance(&s1, &s3), 2);
        assert_eq!(slot_penalty(&s1, &s3), 10_000);

        assert_eq!(slot_distance(&s1, &s4), 3);
        assert_eq!(slot_penalty(&s1, &s4), 100);

        assert_eq!(slot_distance(&s1, &s5), 4);
        assert_eq!(slot_penalty(&s1, &s5), 0);
    }

    /// Where an athlete ends up (after BYEs): (round, urutan, is atlet1)
    fn find_athlete(res: &BracketResult, id: i64) -> Option<(u32, u32, bool)> {
        for (r, map) in &res.matches {
            for (u, m) in map {
                if m.atlet1_id == Some(id) {
                    return Some((*r, *u, true));
                }
                if m.atlet2_id == Some(id) {
                    return Some((*r, *u, false));
                }
            }
        }
        None
    }

    fn athlete(id: i64, group: &str) -> AthleteInput {
        AthleteInput {
            id,
            name: format!("A{}", id),
            is_priority: false,
            group_key: group.to_string(),
            secondary_key: None,
        }
    }

    fn slot(match_num: u32, first: bool) -> MatchSlot {
        MatchSlot {
            match_num,
            position: if first { SlotPosition::Atlet1 } else { SlotPosition::Atlet2 },
        }
    }

    #[test]
    fn test_manual_assignment_keeps_pairings_and_advances_byes() {
        let athletes: Vec<AthleteInput> =
            (1..=5).map(|i| athlete(i, &format!("K{}", i))).collect();
        // 1 vs 2 in match 1; 3, 4, 5 alone in their matches (they get BYEs).
        let assignment: HashMap<i64, MatchSlot> = [
            (1, slot(1, true)),
            (2, slot(1, false)),
            (3, slot(3, true)),
            (4, slot(5, true)),
            (5, slot(8, false)),
        ]
        .into_iter()
        .collect();

        let res = build_bracket_from_assignment(&athletes, &assignment, false);

        assert_eq!(find_athlete(&res, 1), Some((1, 1, true)));
        assert_eq!(find_athlete(&res, 2), Some((1, 1, false)));
        for id in 1..=5 {
            let count: usize = res.matches.values()
                .flat_map(|m| m.values())
                .filter(|m| m.atlet1_id == Some(id) || m.atlet2_id == Some(id))
                .count();
            assert_eq!(count, 1, "athlete {} must appear exactly once", id);
        }
        // A lone athlete never stays in round 1: it is advanced past its BYE.
        for m in res.matches[&1].values() {
            assert_eq!(m.atlet1_id.is_some(), m.atlet2_id.is_some(), "round 1 match is a fight or empty");
        }
        assert_eq!(res.collision_count, 0);
    }

    /// Round-1 counts behind a built bracket. An athlete moved up by BYEs is counted in the
    /// first round-1 bout of the subtree it came from (it was alone there).
    fn r1_counts_of(res: &BracketResult) -> [usize; 8] {
        let mut counts = [0usize; 8];
        for (&r, by_u) in &res.matches {
            if r > 4 {
                continue;
            }
            for (&u, m) in by_u {
                for (p, id) in [(0u32, m.atlet1_id), (1u32, m.atlet2_id)] {
                    if id.is_none() {
                        continue;
                    }
                    let idx = if r == 1 { (u - 1) as usize } else { ((2 * (u - 1) + p) << (r - 2)) as usize };
                    counts[idx] += 1;
                }
            }
        }
        counts
    }

    #[test]
    fn test_random_drawing_never_has_unreachable_bouts() {
        for n in 2..=16i64 {
            for _ in 0..40 {
                let athletes: Vec<AthleteInput> = (1..=n).map(|i| athlete(i, &format!("K{}", i % 4))).collect();
                let res = build_bracket_in_memory(&athletes, 1, false);
                let counts = r1_counts_of(&res);
                assert!(unreachable_bouts(&counts).is_empty(), "n={n}: random drawing gave {:?}", counts);
            }
        }
    }

    #[test]
    fn test_unreachable_bouts() {
        // 6 athletes alone in bouts 1-6: quarterfinal 12 is empty, so semifinal 14 waits forever.
        assert_eq!(unreachable_bouts(&[1, 1, 1, 1, 1, 1, 0, 0]), vec![14]);
        // Everyone in the first quarter: semifinal 13 and the final have an empty side.
        assert_eq!(unreachable_bouts(&[2, 2, 0, 0, 0, 0, 0, 0]), vec![13, 15]);
        // A round-1 winner whose neighbouring bout is empty waits forever in the quarterfinal.
        assert_eq!(unreachable_bouts(&[2, 0, 1, 1, 1, 1, 1, 1]), vec![9]);
        // A lone athlete opposite an empty side is a plain BYE.
        assert!(unreachable_bouts(&[1, 0, 1, 1, 1, 1, 1, 1]).is_empty());
        assert!(unreachable_bouts(&[1, 1, 1, 1, 1, 1, 1, 1]).is_empty());
        assert!(unreachable_bouts(&[2, 2, 2, 2, 2, 2, 2, 2]).is_empty());
    }

    #[test]
    fn test_manual_assignment_counts_collision() {
        let athletes = vec![athlete(1, "K1"), athlete(2, "K1"), athlete(3, "K2"), athlete(4, "K3")];
        let assignment: HashMap<i64, MatchSlot> = [
            (1, slot(1, true)),
            (2, slot(1, false)),
            (3, slot(5, true)),
            (4, slot(5, false)),
        ]
        .into_iter()
        .collect();
        let res = build_bracket_from_assignment(&athletes, &assignment, true);
        assert_eq!(res.collision_count, 1);
        assert!(res.matches[&1][&1].vr1 && res.matches[&1][&1].vr2, "VR flags set on placed slots");
    }

    #[test]
    fn test_two_seeds_at_very_top_and_bottom() {
        for n in [4usize, 5, 6, 7, 8, 9, 11, 13, 16] {
            for _ in 0..25 {
                let athletes: Vec<AthleteInput> = (1..=n as i64)
                    .map(|i| AthleteInput {
                        id: i,
                        name: format!("A{}", i),
                        is_priority: i <= 2,
                        group_key: format!("K{}", i % 3),
                        secondary_key: None,
                    })
                    .collect();
                let res = build_bracket_in_memory(&athletes, 1, false);
                let mut tops = 0;
                let mut bottoms = 0;
                for id in [1, 2] {
                    let (r, u, first) = find_athlete(&res, id).expect("seed placed");
                    let last_u = match r { 1 => 8, 2 => 4, 3 => 2, _ => 1 };
                    if u == 1 && first {
                        tops += 1;
                    } else if u == last_u && !first {
                        bottoms += 1;
                    }
                }
                assert_eq!((tops, bottoms), (1, 1), "n={}: seeds must take the very top and the very bottom", n);
            }
        }
    }

    #[test]
    fn test_balanced_slots_count() {
        let mut rng = rand::thread_rng();
        for n in 1..=16 {
            let slots = generate_balanced_slots(n, &mut rng);
            assert_eq!(slots.len(), n, "Should generate exactly n slots for n={}", n);
        }
    }

    /// Fewest bouts between an athlete's opening bout and their next one, playing round by
    /// round and top to bottom (the marshalling queue order).
    fn shortest_first_rest(r1_counts: &[usize; 8]) -> usize {
        let mut athletes = r1_counts.to_vec();
        let mut last_bout: Vec<Option<usize>> = vec![None; 8];
        let mut played = 0;
        for (m, n) in athletes.iter().enumerate() {
            if *n == 2 {
                last_bout[m] = Some(played);
                played += 1;
            }
        }
        while athletes.len() > 1 {
            let mut next_last = Vec::new();
            let mut shortest: Option<usize> = None;
            for j in 0..athletes.len() / 2 {
                let feeders = [last_bout[2 * j], last_bout[2 * j + 1]];
                if athletes[2 * j] > 0 && athletes[2 * j + 1] > 0 {
                    for f in feeders.into_iter().flatten() {
                        let gap = played - f - 1;
                        shortest = Some(shortest.map_or(gap, |s| s.min(gap)));
                    }
                    next_last.push(Some(played));
                    played += 1;
                } else {
                    next_last.push(feeders[0].or(feeders[1]));
                }
            }
            if let Some(s) = shortest {
                return s;
            }
            athletes = athletes.chunks(2).map(|p| p[0] + p[1]).collect();
            last_bout = next_last;
        }
        usize::MAX
    }

    #[test]
    fn test_opening_bout_winners_get_rest() {
        assert_eq!(shortest_first_rest(&[2, 1, 1, 1, 1, 2, 1, 1]), 1, "the layout this rule replaces");
        let mut rng = rand::thread_rng();
        for (n, rest) in [(5, 1), (6, 1), (7, 1), (8, 1), (9, 3), (10, 2), (11, 3), (12, 3), (13, 3), (14, 3), (15, 3), (16, 3)] {
            for _ in 0..200 {
                let mut counts = [0usize; 8];
                for s in generate_balanced_slots(n, &mut rng) {
                    counts[s.match_num as usize - 1] += 1;
                }
                assert!(shortest_first_rest(&counts) >= rest, "n={n}: {counts:?}");
                let top: usize = counts[..4].iter().sum();
                assert!(top.abs_diff(n - top) <= 1, "n={n}: halves out of balance {counts:?}");
            }
        }
    }

    #[test]
    fn test_opening_bouts_are_still_drawn_at_random() {
        // 10 athletes, 2 opening bouts: each athlete plays one in 4 of 10 drawings.
        let athletes: Vec<AthleteInput> = (1..=10).map(|i| athlete(i, &format!("K{i}"))).collect();
        let runs = 1500;
        let mut fights = [0usize; 10];
        for _ in 0..runs {
            let res = build_bracket_in_memory(&athletes, 1, false);
            for m in res.matches[&1].values() {
                if let (Some(a), Some(b)) = (m.atlet1_id, m.atlet2_id) {
                    fights[a as usize - 1] += 1;
                    fights[b as usize - 1] += 1;
                }
            }
        }
        for f in fights {
            // 600 expected, standard deviation 19: this band is more than 6 of them wide
            assert!((480..=720).contains(&f), "uneven drawing: {fights:?}");
        }
    }

    #[test]
    fn test_split_athletes_into_pools_parity() {
        let athletes: Vec<AthleteInput> = (1..=17)
            .map(|i| AthleteInput {
                id: i,
                name: format!("Athlete {}", i),
                is_priority: i <= 2,
                group_key: format!("Club {}", i % 3),
                secondary_key: None,
            })
            .collect();

        let pools = split_athletes_into_pools(&athletes, 2);
        assert_eq!(pools.len(), 2);
        assert_eq!(pools[0].len() + pools[1].len(), 17);
        let diff = (pools[0].len() as isize - pools[1].len() as isize).abs();
        assert!(diff <= 1, "Pool athlete counts must differ by at most 1, got diff={}", diff);

        // Verify priority athletes are distributed across both pools
        let prio0 = pools[0].iter().filter(|a| a.is_priority).count();
        let prio1 = pools[1].iter().filter(|a| a.is_priority).count();
        assert_eq!(prio0 + prio1, 2);
        assert_eq!(prio0, 1);
        assert_eq!(prio1, 1);
    }

    #[test]
    fn test_split_athletes_into_four_pools() {
        let athletes: Vec<AthleteInput> = (1..=33)
            .map(|i| AthleteInput {
                id: i,
                name: format!("Athlete {}", i),
                is_priority: false,
                group_key: format!("Club {}", i % 4),
                secondary_key: None,
            })
            .collect();

        let pools = split_athletes_into_pools(&athletes, 4);
        assert_eq!(pools.len(), 4);
        let total: usize = pools.iter().map(|p| p.len()).sum();
        assert_eq!(total, 33);
        for i in 0..4 {
            for j in i + 1..4 {
                let diff = (pools[i].len() as isize - pools[j].len() as isize).abs();
                assert!(diff <= 1, "Pool counts {} and {} diff must be <= 1", pools[i].len(), pools[j].len());
            }
        }
    }

    #[test]
    fn test_build_bracket_with_single_athlete_advances_to_final() {
        let athletes = vec![AthleteInput {
            id: 101,
            name: "Sole Competitor".into(),
            is_priority: true,
            group_key: "Solo".into(),
            secondary_key: None,
        }];

        let result = build_bracket_in_memory(&athletes, 1, false);
        assert_eq!(result.collision_count, 0);

        // A single competitor has empty branches everywhere and should advance to Round 4 (Final)
        let r4_match = result.matches.get(&4).unwrap().get(&1).unwrap();
        assert!(
            r4_match.atlet1_id == Some(101) || r4_match.atlet2_id == Some(101),
            "Sole competitor should advance all the way to Round 4 (Final)"
        );
    }

    #[test]
    fn test_build_bracket_two_teammates_opposite_halves() {
        let athletes = vec![
            AthleteInput { id: 1, name: "Teammate 1".into(), is_priority: false, group_key: "KlubA".into(), secondary_key: None },
            AthleteInput { id: 2, name: "Teammate 2".into(), is_priority: false, group_key: "KlubA".into(), secondary_key: None },
        ];

        let result = build_bracket_in_memory(&athletes, 1, false);
        assert_eq!(result.collision_count, 0);

        // Both should advance and not meet in Round 1
        let r1_matches = result.matches.get(&1).unwrap();
        for (_, m) in r1_matches {
            assert!(!(m.atlet1_id.is_some() && m.atlet2_id.is_some()), "Teammates must not face each other in Round 1");
        }
    }

    #[test]
    fn test_wkf_repechage_standard_16_bracket() {
        use super::*;

        // 3 athletes defeated by Finalist 1 (R1, R2, R3/semifinal)
        let losers_a = vec![101, 102, 103];
        // 3 athletes defeated by Finalist 2 (R1, R2, R3/semifinal)
        let losers_b = vec![201, 202, 203];

        let plan = build_wkf_repechage_plan(&losers_a, &losers_b);
        assert_eq!(plan.direct_bronze_a, None);
        assert_eq!(plan.direct_bronze_b, None);
        assert_eq!(plan.matches.len(), 4);

        // Round 1: Pool A match (urutan 1) and Pool B match (urutan 2)
        let r1_a = plan.matches.iter().find(|m| m.round == 1 && m.urutan == 1).unwrap();
        assert_eq!(r1_a.atlet1_id, Some(101));
        assert_eq!(r1_a.atlet2_id, Some(102));
        assert_eq!(r1_a.is_medal_match, false);

        let r1_b = plan.matches.iter().find(|m| m.round == 1 && m.urutan == 2).unwrap();
        assert_eq!(r1_b.atlet1_id, Some(201));
        assert_eq!(r1_b.atlet2_id, Some(202));
        assert_eq!(r1_b.is_medal_match, false);

        // Round 2 (Final Repechage): Medal matches for Bronze 3A & 3B
        let r2_a = plan.matches.iter().find(|m| m.round == 2 && m.urutan == 1).unwrap();
        assert_eq!(r2_a.atlet1_id, None); // to be filled by winner of R1_A
        assert_eq!(r2_a.atlet2_id, Some(103)); // semifinalist
        assert_eq!(r2_a.is_medal_match, true);

        let r2_b = plan.matches.iter().find(|m| m.round == 2 && m.urutan == 2).unwrap();
        assert_eq!(r2_b.atlet1_id, None); // to be filled by winner of R1_B
        assert_eq!(r2_b.atlet2_id, Some(203)); // semifinalist
        assert_eq!(r2_b.is_medal_match, true);
    }

    #[test]
    fn test_wkf_repechage_with_bye_and_direct_bronze() {
        use super::*;

        // Pool A: Finalist had BYE in R1, only defeated 2 athletes (R2, R3)
        let losers_a = vec![102, 103];
        // Pool B: Only 1 athlete defeated (e.g. small bracket where finalist only fought semifinal)
        let losers_b = vec![203];

        let plan = build_wkf_repechage_plan(&losers_a, &losers_b);
        assert_eq!(plan.direct_bronze_a, None);
        assert_eq!(plan.direct_bronze_b, Some(203)); // Direct Bronze 3B!
        assert_eq!(plan.matches.len(), 1);

        // Pool A only needs 1 direct medal match
        let r1_a = &plan.matches[0];
        assert_eq!(r1_a.round, 1);
        assert_eq!(r1_a.urutan, 1);
        assert_eq!(r1_a.atlet1_id, Some(102));
        assert_eq!(r1_a.atlet2_id, Some(103));
        assert_eq!(r1_a.is_medal_match, true);
    }

    #[test]
    fn test_generate_round_robin_schedule_3_and_4_athletes() {
        use super::*;

        // 3 athletes: N*(N-1)/2 = 3 matches across 3 rounds
        let athletes3 = vec![101, 102, 103];
        let sched3 = generate_round_robin_schedule(&athletes3);
        assert_eq!(sched3.len(), 3);

        // Verify all 3 unique pairs exist and no self-matches
        let mut pairs3 = std::collections::HashSet::new();
        for m in &sched3 {
            assert_ne!(m.atlet1_id, m.atlet2_id);
            let mut pair = [m.atlet1_id, m.atlet2_id];
            pair.sort();
            pairs3.insert((pair[0], pair[1]));
        }
        assert_eq!(pairs3.len(), 3);
        assert!(pairs3.contains(&(101, 102)));
        assert!(pairs3.contains(&(101, 103)));
        assert!(pairs3.contains(&(102, 103)));

        // 4 athletes: 4*3/2 = 6 matches across 3 rounds
        let athletes4 = vec![1, 2, 3, 4];
        let sched4 = generate_round_robin_schedule(&athletes4);
        assert_eq!(sched4.len(), 6);

        let mut pairs4 = std::collections::HashSet::new();
        for m in &sched4 {
            assert_ne!(m.atlet1_id, m.atlet2_id);
            let mut pair = [m.atlet1_id, m.atlet2_id];
            pair.sort();
            pairs4.insert((pair[0], pair[1]));
        }
        assert_eq!(pairs4.len(), 6);
    }
    /// Every pool size meets once per pair, changes belt at most once and, from 5 athletes up,
    /// never fights two bouts in a row.
    #[test]
    fn round_robin_schedule_follows_the_belt_and_rest_rules() {
        use super::*;
        use std::collections::{HashMap, HashSet};

        for n in 2..=12i64 {
            let ids: Vec<i64> = (1..=n).collect();
            let sched = generate_round_robin_schedule(&ids);
            assert_eq!(sched.len() as i64, n * (n - 1) / 2, "bouts for {n}");
            let pairs: HashSet<(i64, i64)> =
                sched.iter().map(|m| (m.atlet1_id.min(m.atlet2_id), m.atlet1_id.max(m.atlet2_id))).collect();
            assert_eq!(pairs.len(), sched.len(), "each pair once for {n}");
            assert_eq!(sched.last().unwrap().round as i64, if n % 2 == 1 { n } else { n - 1 });

            let mut per_round: HashMap<i32, HashSet<i64>> = HashMap::new();
            let mut belts: HashMap<i64, Vec<bool>> = HashMap::new();
            for m in &sched {
                let seen = per_round.entry(m.round).or_default();
                assert!(seen.insert(m.atlet1_id) && seen.insert(m.atlet2_id), "one bout per round for {n}");
                belts.entry(m.atlet1_id).or_default().push(true);
                belts.entry(m.atlet2_id).or_default().push(false);
            }
            for (id, worn) in &belts {
                let changes = worn.windows(2).filter(|w| w[0] != w[1]).count();
                assert!(changes <= 1, "athlete {id} of {n} changes belt {changes} times");
            }
            if n >= 5 {
                for w in sched.windows(2) {
                    let first = [w[0].atlet1_id, w[0].atlet2_id];
                    assert!(
                        !first.contains(&w[1].atlet1_id) && !first.contains(&w[1].atlet2_id),
                        "two bouts in a row for {n}: {w:?}"
                    );
                }
            }
        }
    }

    /// The 7-athlete pool is the workbook's own bout list (sheet "Matriks Kumite -75 Putra").
    #[test]
    fn round_robin_schedule_of_seven_matches_the_workbook() {
        use super::*;
        let bouts: Vec<(i64, i64)> = generate_round_robin_schedule(&[1, 2, 3, 4, 5, 6, 7])
            .iter()
            .map(|m| (m.atlet1_id, m.atlet2_id))
            .collect();
        assert_eq!(
            bouts,
            [
                (7, 6), (1, 3), (4, 2), (7, 3), (4, 6), (1, 5), (6, 3), (7, 2), (4, 5), (6, 2), (1, 4),
                (3, 5), (6, 1), (7, 5), (3, 2), (6, 5), (7, 4), (2, 1), (3, 4), (2, 5), (7, 1)
            ]
        );
    }

    #[test]
    fn test_dual_anti_bentrok_contingent_and_perguruan() {
        use super::*;

        let athletes = vec![
            AthleteInput {
                id: 1,
                name: "Athlete 1 (Utusan 1, Inkai)".into(),
                is_priority: false,
                group_key: "U_1".into(),
                secondary_key: Some("P_Inkai".into()),
            },
            AthleteInput {
                id: 2,
                name: "Athlete 2 (Utusan 1, Lemkari)".into(),
                is_priority: false,
                group_key: "U_1".into(), // Same Utusan as 1
                secondary_key: Some("P_Lemkari".into()),
            },
            AthleteInput {
                id: 3,
                name: "Athlete 3 (Utusan 2, Inkai)".into(),
                is_priority: false,
                group_key: "U_2".into(),
                secondary_key: Some("P_Inkai".into()), // Same Perguruan as 1
            },
            AthleteInput {
                id: 4,
                name: "Athlete 4 (Utusan 3, KKI)".into(),
                is_priority: false,
                group_key: "U_3".into(),
                secondary_key: Some("P_KKI".into()),
            },
        ];

        let result = build_bracket_in_memory(&athletes, 1, false);
        assert_eq!(result.collision_count, 0, "No contingent or perguruan collisions should occur in Round 1");

        // Verify round 1 matchups: Athlete 1 must NOT be paired with Athlete 2 or Athlete 3
        let r1 = result.matches.get(&1).unwrap();
        for (_, m) in r1 {
            if let (Some(a1), Some(a2)) = (m.atlet1_id, m.atlet2_id) {
                let pair = (a1.min(a2), a1.max(a2));
                assert_ne!(pair, (1, 2), "Athlete 1 & 2 share same Utusan and must not fight in Round 1");
                assert_ne!(pair, (1, 3), "Athlete 1 & 3 share same Perguruan and must not fight in Round 1");
            }
        }
    }
}
