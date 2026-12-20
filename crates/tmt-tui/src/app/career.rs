// SPDX-License-Identifier: GPL-3.0-only
//! Gaia Career profile, `career.v1.json` persistence, 100-card inventory settlement & overflow
//! discard impact analyzer, 32-rank Collector breakdown, natural chapter progression,
//! Deck Select, Treno 3-Round Tournament, and 100-Card Multi-Copy Binder state (`app/career.rs`).

use crate::data::{Data, Locale, pick4, region_available};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use tmt_ai::AiDifficulty;
use tmt_core::{
    CARD_COUNT, CardInstance, CardType, CareerError, CollectorLevel, HAND_SIZE, INVENTORY_CAP,
    Inventory, MatchSettlement, MatchState, Mulberry32, Owner, TournamentAdvance, WorldNpc,
    WorldProgressNode, WorldRegion,
};

/// Persistent Gaia career save file (`career.v1.json`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CareerProfile {
    pub schema_version: u8,
    pub inventory: Inventory,
    pub progress_flags: BTreeSet<String>,
    pub defeated_npcs: BTreeMap<String, u32>,
    pub wins: u32,
    pub losses: u32,
    pub draws: u32,
    pub tournament_titles: u32,
    pub tournament_round_wins: u8,
    pub treno_r2_branch: usize,
    pub wins_since_chapter: u32,
    pub rng_seed: u32,
    #[serde(default)]
    pub selected_region_idx: usize,
}

/// Collector score breakdown matching PS1 FF9 0..=1700 rules (`tmt_core::collector_level`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CollectorBreakdown {
    pub level: CollectorLevel,
    pub unique_species: usize,
    pub species_points: u16,
    pub unique_arrows: usize,
    pub arrow_points: u16,
    pub upgrade_points: u16,
    pub next_rank_points: Option<u16>,
}

/// Canonical 32 PS1 Collector ranks (`(threshold, rank_title)`).
pub const COLLECTOR_RANK_TABLE: [(u16, &str); 32] = [
    (0, "Beginner"),
    (300, "Novice"),
    (400, "Player"),
    (500, "Senior"),
    (600, "Fan"),
    (700, "Leader"),
    (800, "Coach"),
    (900, "Advisor"),
    (1000, "Director"),
    (1100, "Dealer"),
    (1200, "Trader"),
    (1250, "Commander"),
    (1300, "Doctor"),
    (1320, "Professor"),
    (1330, "Veteran"),
    (1340, "Freak"),
    (1350, "Champion"),
    (1360, "Analyst"),
    (1370, "General"),
    (1380, "Expert"),
    (1390, "Shark"),
    (1400, "Specialist"),
    (1420, "Elder"),
    (1470, "Dominator"),
    (1510, "Maestro"),
    (1550, "King"),
    (1600, "Wizard"),
    (1650, "Authority"),
    (1680, "Emperor"),
    (1690, "Pro"),
    (1698, "Master"),
    (1700, "The Collector"),
];

impl CareerProfile {
    /// Start a fresh Gaia career from Alexandria with the canonical 5 starter cards.
    pub fn new_career(data: &Data, seed: u32) -> Self {
        let mut rng = Mulberry32::new(seed);
        let starter: Vec<CardInstance> = data
            .world
            .starter_deck
            .iter()
            .map(|&id| data.roll_card(id, &mut rng))
            .collect();
        let inventory = Inventory::new(starter).expect("5 starter cards fit cap");
        let mut progress_flags = BTreeSet::new();
        progress_flags.insert("alexandria_start".to_string());

        Self {
            schema_version: 1,
            inventory,
            progress_flags,
            defeated_npcs: BTreeMap::new(),
            wins: 0,
            losses: 0,
            draws: 0,
            tournament_titles: 0,
            tournament_round_wins: 0,
            treno_r2_branch: 0,
            wins_since_chapter: 0,
            rng_seed: seed.wrapping_add(17),
            selected_region_idx: 0,
        }
    }

    pub fn total_matches(&self) -> u32 {
        self.wins + self.losses + self.draws
    }

    /// Guarantee player always holds at least 5 cards (Gaia emergency supply if wiped out).
    pub fn ensure_minimum_hand(&mut self, data: &Data) -> usize {
        let cur = self.inventory.cards().len();
        if cur >= HAND_SIZE {
            return 0;
        }
        let needed = HAND_SIZE - cur;
        let mut rng = Mulberry32::new(self.rng_seed);
        self.rng_seed = self.rng_seed.wrapping_add(31);
        let incoming: Vec<CardInstance> = (0..needed)
            .map(|i| {
                let id = data.world.starter_deck[i % HAND_SIZE];
                data.roll_card(id, &mut rng)
            })
            .collect();
        let _ = self.inventory.acquire(&incoming, &[]);
        needed
    }

    pub fn unique_species_count(&self) -> usize {
        let mut seen = [false; CARD_COUNT];
        for c in self.inventory.cards() {
            seen[usize::from(c.species_id)] = true;
        }
        seen.iter().filter(|&&v| v).count()
    }

    pub fn collector_breakdown(&self) -> CollectorBreakdown {
        let cards = self.inventory.cards();
        let mut seen_species = [false; CARD_COUNT];
        let mut seen_arrows = [false; 256];
        let mut upgrade_points = 0u16;
        for c in cards {
            seen_species[usize::from(c.species_id)] = true;
            seen_arrows[usize::from(c.arrows.0)] = true;
            upgrade_points += match c.card_type {
                CardType::P | CardType::M => 0,
                CardType::X => 1,
                CardType::A => 2,
            };
        }
        let unique_species = seen_species.iter().filter(|&&v| v).count();
        let unique_arrows = seen_arrows.iter().filter(|&&v| v).count();
        let level = self.inventory.collector_level();
        let next_rank_points = COLLECTOR_RANK_TABLE
            .iter()
            .find(|&&(pts, _)| pts > level.points)
            .map(|&(pts, _)| pts);

        CollectorBreakdown {
            level,
            unique_species,
            species_points: (unique_species as u16) * 10,
            unique_arrows,
            arrow_points: (unique_arrows as u16) * 5,
            upgrade_points: upgrade_points.min(200),
            next_rank_points,
        }
    }

    pub fn copies_of_species(&self, species_id: u8) -> Vec<CardInstance> {
        self.inventory
            .cards()
            .iter()
            .copied()
            .filter(|c| c.species_id == species_id)
            .collect()
    }

    /// Return the next story progression node whose prerequisites are satisfied
    /// (excluding tournament round completions which are awarded by tournament wins).
    pub fn next_unlockable_chapter<'a>(&self, data: &'a Data) -> Option<&'a WorldProgressNode> {
        data.world.progression.iter().find(|node| {
            !self.progress_flags.contains(&node.id)
                && !matches!(
                    node.id.as_str(),
                    "treno_round_1_won" | "treno_round_2_won" | "treno_tournament_finished"
                )
                && node
                    .requires
                    .iter()
                    .all(|req| self.progress_flags.contains(req))
        })
    }

    /// Whether the ceremonial "Advance to Next Chapter" button is lit.
    /// Requires at least 1 victory in the current chapter (or having defeated at least 1 NPC).
    pub fn can_advance_chapter(&self, data: &Data) -> bool {
        self.next_unlockable_chapter(data).is_some() && self.wins_since_chapter >= 1
    }

    /// Advance the next unlocked story chapter and reset the chapter win counter.
    pub fn advance_next_chapter(&mut self, data: &Data) -> Option<String> {
        let next = self.next_unlockable_chapter(data)?.id.clone();
        self.progress_flags.insert(next.clone());
        // If tournament just started, ensure Treno is unlocked too
        if next == "treno_tournament_started" {
            self.progress_flags.insert("treno_first_visit".to_string());
        }
        self.wins_since_chapter = 0;
        Some(next)
    }

    pub fn is_tournament_unlocked(&self, data: &Data) -> bool {
        self.progress_flags.contains(&data.world.tournament.unlock)
    }

    pub fn current_tournament_round(&self, data: &Data) -> u8 {
        for round in &data.world.tournament.rounds {
            if !self.progress_flags.contains(&round.completion) {
                return round.round;
            }
        }
        // Tournament completed — allow replaying from Round 1 for more titles!
        1
    }

    pub fn tournament_round_npc<'a>(&self, data: &'a Data, round_num: u8) -> Option<&'a WorldNpc> {
        let round = data
            .world
            .tournament
            .rounds
            .iter()
            .find(|r| r.round == round_num)?;
        if round.opponent_ids.len() > 1 {
            let idx = self.treno_r2_branch % round.opponent_ids.len();
            data.world.npc(&round.opponent_ids[idx])
        } else {
            round.opponent_ids.first().and_then(|id| data.world.npc(id))
        }
    }

    /// Apply a completed Treno Tournament match result (aligned with PS1 rules & WR1-A1).
    pub fn record_tournament_result(
        &mut self,
        data: &Data,
        round_num: u8,
        winner: Owner,
    ) -> String {
        let Some(round) = data
            .world
            .tournament
            .rounds
            .iter()
            .find(|r| r.round == round_num)
        else {
            return String::new();
        };

        let advanced = match round.advance_on {
            TournamentAdvance::Win => winner == Owner::Player,
            TournamentAdvance::DecisiveResult => true,
        };

        if advanced {
            self.progress_flags.insert(round.completion.clone());
            self.tournament_round_wins = round_num;
            if round_num >= 3 {
                if winner == Owner::Player {
                    self.tournament_titles += 1;
                }
                // Reset round flags after crowning so player can enter future tournaments,
                // while keeping `treno_tournament_finished` for Disc 3/4 progression!
                self.progress_flags.remove("treno_round_1_won");
                self.progress_flags.remove("treno_round_2_won");
                self.tournament_round_wins = 0;
                return "tournament_complete".to_string();
            }
            return format!("round_{round_num}_cleared");
        }

        // Loss in Round 1 or 2 resets active tournament run!
        self.progress_flags.remove("treno_round_1_won");
        self.progress_flags.remove("treno_round_2_won");
        self.tournament_round_wins = 0;
        "tournament_reset".to_string()
    }

    /// Map PS1 NPC `ai_level` (0..=4) to `tmt_ai::AiDifficulty`.
    pub fn ai_difficulty_for_npc(npc: &WorldNpc) -> AiDifficulty {
        match npc.ai_level {
            0 => AiDifficulty::Novice,
            1 => AiDifficulty::Adept,
            2 => AiDifficulty::Veteran,
            _ => AiDifficulty::Master,
        }
    }

    /// Resolve localized 4-state NPC dialogue (`challenge`, `win`, `lose`, `draw`).
    pub fn npc_dialogue<'a>(
        data: &'a Data,
        npc: &'a WorldNpc,
        state: &str,
        locale: Locale,
    ) -> &'a str {
        if let Some(line) = npc.dialogue.get(state) {
            return data.text(locale, &line.i18n_key);
        }
        let fallback_key = match state {
            "win" => "victory",
            "lose" => "defeat",
            "draw" => "draw",
            _ => "challenge",
        };
        if let Some(line) = data.world.dialogue.get(fallback_key) {
            return data.text(locale, &line.i18n_key);
        }
        pick4(
            locale,
            "来一局四方大师吧！",
            "來一局四方大師吧！",
            "Care for a game of Tetra Master?",
            "クアッドミストで勝負だ！",
        )
    }
}

/// Active context when a match was launched from Gaia Career or Treno Tournament.
#[derive(Debug, Clone)]
pub struct CareerMatchContext {
    pub npc_id: String,
    pub npc_name: String,
    pub region_idx: usize,
    pub played_indices: [usize; HAND_SIZE],
    pub tournament_round: Option<u8>,
}

/// Pending 100-card overflow discard transaction after winning prize card(s).
#[derive(Debug, Clone)]
pub struct PendingDiscard {
    pub settlement: MatchSettlement,
    pub played_indices: [usize; HAND_SIZE],
    pub candidates: Vec<CardInstance>,
    pub required_discards: usize,
    pub selected: BTreeSet<usize>,
    pub cursor: usize,
    pub context: CareerMatchContext,
}

impl PendingDiscard {
    /// Build candidate pool matching `Inventory::settle`'s exact index layout
    /// (retained cards after growth/losses followed by acquired prizes).
    pub fn build(
        inventory: &Inventory,
        played_indices: [usize; HAND_SIZE],
        settlement: MatchSettlement,
        context: CareerMatchContext,
    ) -> Result<Self, CareerError> {
        let mut cards = inventory.cards().to_vec();
        let mut lost = Vec::new();
        for (slot, index) in played_indices.into_iter().enumerate() {
            if index >= cards.len() {
                return Err(CareerError::InvalidIndex(index));
            }
            cards[index] = settlement.grown_hand(Owner::Player)[slot];
            if settlement
                .prizes()
                .iter()
                .any(|o| o.owner == Owner::Player && usize::from(o.hand_slot) == slot)
            {
                lost.push(index);
            }
        }
        lost.sort_unstable_by(|a, b| b.cmp(a));
        for idx in lost {
            cards.remove(idx);
        }
        if settlement.winner() == Owner::Player {
            for origin in settlement.prizes() {
                cards.push(settlement.grown_hand(origin.owner)[usize::from(origin.hand_slot)]);
            }
        }
        let required_discards = cards.len().saturating_sub(INVENTORY_CAP);
        Ok(Self {
            settlement,
            played_indices,
            candidates: cards,
            required_discards,
            selected: BTreeSet::new(),
            cursor: 0,
            context,
        })
    }

    /// Check whether discarding candidate `idx` removes the last copy of its species
    /// or the last copy of its unique arrow bitmask (impacting Collector Points!).
    pub fn collector_impact(&self, idx: usize) -> (bool, bool) {
        let Some(card) = self.candidates.get(idx) else {
            return (false, false);
        };
        let species_count = self
            .candidates
            .iter()
            .enumerate()
            .filter(|&(i, c)| !self.selected.contains(&i) && c.species_id == card.species_id)
            .count();
        let arrow_count = self
            .candidates
            .iter()
            .enumerate()
            .filter(|&(i, c)| !self.selected.contains(&i) && c.arrows == card.arrows)
            .count();
        (species_count <= 1, arrow_count <= 1)
    }

    pub fn toggle_select(&mut self, idx: usize) {
        if idx >= self.candidates.len() {
            return;
        }
        if !self.selected.remove(&idx) {
            self.selected.insert(idx);
        }
    }

    pub fn can_confirm(&self) -> bool {
        self.selected.len() >= self.required_discards
    }

    pub fn commit(self, profile: &mut CareerProfile) -> Result<(), CareerError> {
        let discard: Vec<usize> = self.selected.into_iter().collect();
        profile.inventory.settle(
            Owner::Player,
            self.played_indices,
            &self.settlement,
            &discard,
        )
    }
}

/// Settle a finished Career match. Returns `Ok(Some(PendingDiscard))` if total cards > 100.
pub fn settle_career_match(
    profile: &mut CareerProfile,
    state: &MatchState,
    prize_selection: Option<u8>,
    context: CareerMatchContext,
    data: &Data,
) -> Result<Option<PendingDiscard>, CareerError> {
    let mut rng = Mulberry32::new(profile.rng_seed);
    profile.rng_seed = profile.rng_seed.wrapping_add(53);
    let settlement = MatchSettlement::new(state, prize_selection, &data.cards.cards, &mut rng)?;
    let winner = settlement.winner();

    match profile
        .inventory
        .settle(Owner::Player, context.played_indices, &settlement, &[])
    {
        Ok(()) => {
            finalize_career_records(profile, &context, winner, data);
            Ok(None)
        }
        Err(CareerError::DiscardRequired { .. }) => {
            let pending = PendingDiscard::build(
                &profile.inventory,
                context.played_indices,
                settlement,
                context,
            )?;
            Ok(Some(pending))
        }
        Err(err) => Err(err),
    }
}

pub fn finalize_career_records(
    profile: &mut CareerProfile,
    context: &CareerMatchContext,
    winner: Owner,
    data: &Data,
) {
    if winner == Owner::Player {
        profile.wins += 1;
        profile.wins_since_chapter += 1;
        *profile
            .defeated_npcs
            .entry(context.npc_id.clone())
            .or_insert(0) += 1;
    } else {
        profile.losses += 1;
        profile.ensure_minimum_hand(data);
    }

    if let Some(round) = context.tournament_round {
        profile.record_tournament_result(data, round, winner);
    }
}

/// 3-tier navigation focus inside Gaia World Tour (`Regions -> Locations -> NPCs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WorldFocus {
    #[default]
    Regions,
    Locations,
    Npcs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NpcFilter {
    #[default]
    All,
    Undefeated,
    HighTier,
}

impl NpcFilter {
    pub const fn next(self) -> Self {
        match self {
            Self::All => Self::Undefeated,
            Self::Undefeated => Self::HighTier,
            Self::HighTier => Self::All,
        }
    }

    pub const fn label(self, locale: Locale) -> &'static str {
        match self {
            Self::All => pick4(locale, "全部 NPC", "全部 NPC", "All NPCs", "全NPC"),
            Self::Undefeated => pick4(locale, "未击败", "未擊敗", "Undefeated", "未撃破"),
            Self::HighTier => pick4(locale, "高阶牌手", "高階牌手", "High Tier", "強敵"),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct WorldTourUi {
    pub focus: WorldFocus,
    pub region_idx: usize,
    pub location_idx: usize,
    pub npc_idx: usize,
    pub filter: NpcFilter,
    pub last_dialogue: Option<(String, String)>,
}

impl WorldTourUi {
    pub fn current_region<'a>(&self, data: &'a Data) -> &'a WorldRegion {
        let idx = self
            .region_idx
            .min(data.world.regions.len().saturating_sub(1));
        &data.world.regions[idx]
    }

    pub fn filtered_npcs<'a>(&self, data: &'a Data, profile: &CareerProfile) -> Vec<&'a WorldNpc> {
        let region = self.current_region(data);
        let loc_id = region
            .locations
            .get(self.location_idx)
            .map(|l| l.id.as_str());
        let unlocked = region_available(region, &profile.progress_flags);
        region
            .npcs
            .iter()
            .filter(|npc| {
                if let Some(lid) = loc_id
                    && self.focus != WorldFocus::Regions
                    && npc.location_id != lid
                {
                    return false;
                }
                if !unlocked && self.filter == NpcFilter::Undefeated {
                    return false;
                }
                match self.filter {
                    NpcFilter::All => true,
                    NpcFilter::Undefeated => !profile.defeated_npcs.contains_key(&npc.id),
                    NpcFilter::HighTier => npc.ai_level >= 2,
                }
            })
            .collect()
    }
}

/// Sort mode for QBT-grade 3-column Deck Select.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[allow(clippy::enum_variant_names)]
pub enum DeckSortMode {
    #[default]
    BySpeciesId,
    ByAttack,
    ByPDef,
    ByMDef,
    ByArrows,
    ByType,
}

impl DeckSortMode {
    pub const fn next(self) -> Self {
        match self {
            Self::BySpeciesId => Self::ByAttack,
            Self::ByAttack => Self::ByPDef,
            Self::ByPDef => Self::ByMDef,
            Self::ByMDef => Self::ByArrows,
            Self::ByArrows => Self::ByType,
            Self::ByType => Self::BySpeciesId,
        }
    }

    pub const fn label(self, locale: Locale) -> &'static str {
        match self {
            Self::BySpeciesId => pick4(locale, "按编号", "按編號", "By #ID", "番号順"),
            Self::ByAttack => pick4(locale, "按攻击力", "按攻擊力", "By ATK", "攻撃力順"),
            Self::ByPDef => pick4(locale, "按物防", "按物防", "By PDEF", "物防順"),
            Self::ByMDef => pick4(locale, "按魔防", "按魔防", "By MDEF", "魔防順"),
            Self::ByArrows => pick4(locale, "按箭头数", "按箭頭數", "By Arrows", "矢印数順"),
            Self::ByType => pick4(locale, "按类型", "按類型", "By Type", "タイプ順"),
        }
    }
}

/// Card combat type filter for 3-column Deck Select (`All / P / M / X / A`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DeckTypeFilter {
    #[default]
    All,
    P,
    M,
    X,
    A,
}

impl DeckTypeFilter {
    pub const fn next(self) -> Self {
        match self {
            Self::All => Self::P,
            Self::P => Self::M,
            Self::M => Self::X,
            Self::X => Self::A,
            Self::A => Self::All,
        }
    }

    pub const fn matches(self, card_type: CardType) -> bool {
        match self {
            Self::All => true,
            Self::P => matches!(card_type, CardType::P),
            Self::M => matches!(card_type, CardType::M),
            Self::X => matches!(card_type, CardType::X),
            Self::A => matches!(card_type, CardType::A),
        }
    }

    pub const fn label(self, locale: Locale) -> &'static str {
        match self {
            Self::All => pick4(locale, "全部", "全部", "All", "全型"),
            Self::P => "P",
            Self::M => "M",
            Self::X => "X",
            Self::A => "A",
        }
    }
}

/// Live 8-way arrow coverage & combat balance telemetry for the selected battle hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DeckTacticalRadar {
    /// Counts for `[NW, N, NE, W, E, SW, S, SE]`.
    pub arrow_counts: [u8; 8],
    /// Counts for `[P, M, X, A]`.
    pub type_counts: [u8; 4],
    /// Average raw stats (0..=255).
    pub avg_atk: u8,
    pub avg_pdef: u8,
    pub avg_mdef: u8,
    /// Number of directions (out of 8) with zero arrow coverage.
    pub uncovered_dirs: u8,
}

impl DeckTacticalRadar {
    pub const RADAR_DIRS: [tmt_core::Direction; 8] = [
        tmt_core::Direction::NW,
        tmt_core::Direction::N,
        tmt_core::Direction::NE,
        tmt_core::Direction::W,
        tmt_core::Direction::E,
        tmt_core::Direction::SW,
        tmt_core::Direction::S,
        tmt_core::Direction::SE,
    ];

    pub fn compute(cards: &[CardInstance]) -> Self {
        if cards.is_empty() {
            return Self {
                uncovered_dirs: 8,
                ..Self::default()
            };
        }
        let mut arrow_counts = [0u8; 8];
        let mut type_counts = [0u8; 4];
        let mut sum_atk = 0u32;
        let mut sum_pdef = 0u32;
        let mut sum_mdef = 0u32;
        for c in cards {
            for (idx, &dir) in Self::RADAR_DIRS.iter().enumerate() {
                if c.arrows.contains(dir) {
                    arrow_counts[idx] = arrow_counts[idx].saturating_add(1);
                }
            }
            match c.card_type {
                CardType::P => type_counts[0] += 1,
                CardType::M => type_counts[1] += 1,
                CardType::X => type_counts[2] += 1,
                CardType::A => type_counts[3] += 1,
            }
            sum_atk += u32::from(c.atk);
            sum_pdef += u32::from(c.pdef);
            sum_mdef += u32::from(c.mdef);
        }
        let n = cards.len() as u32;
        let uncovered_dirs = arrow_counts.iter().filter(|&&c| c == 0).count() as u8;
        Self {
            arrow_counts,
            type_counts,
            avg_atk: (sum_atk / n) as u8,
            avg_pdef: (sum_pdef / n) as u8,
            avg_mdef: (sum_mdef / n) as u8,
            uncovered_dirs,
        }
    }
}

#[derive(Debug, Clone)]
pub struct DeckSelectUi {
    pub npc_id: String,
    pub npc_name: String,
    pub region_idx: usize,
    pub tournament_round: Option<u8>,
    pub sort: DeckSortMode,
    pub type_filter: DeckTypeFilter,
    pub cursor: usize,
    /// Inventory indices selected for the 5-card battle hand.
    pub selected_indices: Vec<usize>,
}

impl DeckSelectUi {
    pub fn new(
        npc_id: String,
        npc_name: String,
        region_idx: usize,
        tournament_round: Option<u8>,
    ) -> Self {
        Self {
            npc_id,
            npc_name,
            region_idx,
            tournament_round,
            sort: DeckSortMode::ByAttack,
            type_filter: DeckTypeFilter::All,
            cursor: 0,
            selected_indices: Vec::new(),
        }
    }

    /// Return filtered & sorted inventory indices matching `type_filter` and `sort`.
    pub fn sorted_inventory_indices(&self, profile: &CareerProfile, _data: &Data) -> Vec<usize> {
        let cards = profile.inventory.cards();
        let mut indices: Vec<usize> = (0..cards.len())
            .filter(|&i| self.type_filter.matches(cards[i].card_type))
            .collect();
        indices.sort_by(|&a, &b| {
            let ca = cards[a];
            let cb = cards[b];
            match self.sort {
                DeckSortMode::BySpeciesId => ca
                    .species_id
                    .cmp(&cb.species_id)
                    .then_with(|| cb.atk.cmp(&ca.atk)),
                DeckSortMode::ByAttack => {
                    let sa = u16::from(ca.atk)
                        + u16::from(ca.pdef)
                        + u16::from(ca.mdef)
                        + u16::from(ca.arrows.0.count_ones() as u8) * 10;
                    let sb = u16::from(cb.atk)
                        + u16::from(cb.pdef)
                        + u16::from(cb.mdef)
                        + u16::from(cb.arrows.0.count_ones() as u8) * 10;
                    cb.atk.cmp(&ca.atk).then_with(|| sb.cmp(&sa))
                }
                DeckSortMode::ByPDef => cb.pdef.cmp(&ca.pdef).then_with(|| cb.atk.cmp(&ca.atk)),
                DeckSortMode::ByMDef => cb.mdef.cmp(&ca.mdef).then_with(|| cb.atk.cmp(&ca.atk)),
                DeckSortMode::ByArrows => cb
                    .arrows
                    .0
                    .count_ones()
                    .cmp(&ca.arrows.0.count_ones())
                    .then_with(|| cb.atk.cmp(&ca.atk)),
                DeckSortMode::ByType => {
                    let rank = |t: CardType| match t {
                        CardType::A => 3u8,
                        CardType::X => 2,
                        CardType::M => 1,
                        CardType::P => 0,
                    };
                    rank(cb.card_type)
                        .cmp(&rank(ca.card_type))
                        .then_with(|| cb.atk.cmp(&ca.atk))
                }
            }
        });
        indices
    }

    pub fn tactical_radar(&self, profile: &CareerProfile) -> DeckTacticalRadar {
        let selected: Vec<CardInstance> = self
            .selected_indices
            .iter()
            .filter_map(|&idx| profile.inventory.cards().get(idx).copied())
            .collect();
        DeckTacticalRadar::compute(&selected)
    }

    pub fn toggle_card(&mut self, inv_idx: usize) {
        if let Some(pos) = self.selected_indices.iter().position(|&i| i == inv_idx) {
            self.selected_indices.remove(pos);
        } else if self.selected_indices.len() < HAND_SIZE {
            self.selected_indices.push(inv_idx);
        }
    }

    pub fn remove_slot(&mut self, slot: usize) {
        if slot < self.selected_indices.len() {
            self.selected_indices.remove(slot);
        }
    }

    /// `[A]` Auto-fill the strongest 5 cards from full player inventory.
    pub fn auto_fill_top5(&mut self, profile: &CareerProfile, data: &Data) {
        let saved_sort = self.sort;
        let saved_filter = self.type_filter;
        self.sort = DeckSortMode::ByAttack;
        self.type_filter = DeckTypeFilter::All;
        let top = self.sorted_inventory_indices(profile, data);
        self.sort = saved_sort;
        self.type_filter = saved_filter;
        self.selected_indices = top.into_iter().take(HAND_SIZE).collect();
    }

    pub fn ready_hand(&self) -> Option<[usize; HAND_SIZE]> {
        if self.selected_indices.len() == HAND_SIZE {
            Some([
                self.selected_indices[0],
                self.selected_indices[1],
                self.selected_indices[2],
                self.selected_indices[3],
                self.selected_indices[4],
            ])
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BinderFilter {
    #[default]
    All,
    Uncollected,
    Owned,
}

impl BinderFilter {
    pub const fn next(self) -> Self {
        match self {
            Self::All => Self::Uncollected,
            Self::Uncollected => Self::Owned,
            Self::Owned => Self::All,
        }
    }

    pub const fn label(self, locale: Locale) -> &'static str {
        match self {
            Self::All => pick4(locale, "全部 100 种", "全部 100 種", "All 100", "全100種"),
            Self::Uncollected => pick4(locale, "未收集", "未收集", "Uncollected", "未所持"),
            Self::Owned => pick4(locale, "已持有", "已持有", "Owned", "所持済"),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct BinderUi {
    pub species_cursor: usize, // 0..100
    pub copy_cursor: usize,    // index into owned copies of current species
    pub filter: BinderFilter,
    pub show_collector_hall: bool,
    pub hall_scroll: usize,
}

impl BinderUi {
    pub fn step_copy(&mut self, delta: isize, copies_len: usize) {
        if copies_len == 0 {
            self.copy_cursor = 0;
        } else {
            self.copy_cursor =
                (self.copy_cursor as isize + delta).rem_euclid(copies_len as isize) as usize;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tmt_core::Arrows;

    #[test]
    fn career_settlement_and_100_card_overflow_discard_work() {
        let data = Data::load(None).expect("data");
        let mut profile = CareerProfile::new_career(&data, 2000);
        assert_eq!(profile.inventory.cards().len(), 5);

        // Fill inventory to exact 100 cards
        let mut rng = Mulberry32::new(77);
        let extra: Vec<CardInstance> = (0..95)
            .map(|i| data.roll_card((i % 50) as u8, &mut rng))
            .collect();
        profile.inventory.acquire(&extra, &[]).unwrap();
        assert_eq!(profile.inventory.cards().len(), INVENTORY_CAP);

        // Build a finished player-win match using slots 0..5 from inventory
        let p1_hand: [CardInstance; 5] = std::array::from_fn(|i| profile.inventory.cards()[i]);
        let p2_hand: [CardInstance; 5] = std::array::from_fn(|i| CardInstance {
            species_id: 65 + i as u8,
            arrows: Arrows(0),
            atk: 1,
            pdef: 1,
            mdef: 1,
            card_type: CardType::P,
        });
        // Make p1 cards strong with all arrows so player wins easily
        let mut strong_p1 = p1_hand;
        for c in &mut strong_p1 {
            c.arrows = Arrows(0b1111_1111);
            c.atk = 240;
        }
        // Replace first 5 in inventory to match strong_p1
        let mut rebuilt = profile.inventory.cards().to_vec();
        rebuilt[..5].copy_from_slice(&strong_p1);
        profile.inventory = Inventory::new(rebuilt).unwrap();

        let mut state =
            MatchState::with_layout(10, [strong_p1, p2_hand], &[], Owner::Player).unwrap();
        let mut step = 0usize;
        while !matches!(state.phase(), tmt_core::MatchPhase::Finished(_)) {
            let mv = state.legal_moves()[0];
            state.apply_action(mv).unwrap();
            step += 1;
            assert!(step < 40);
        }
        let prize_pos = match state.phase() {
            tmt_core::MatchPhase::Finished(tmt_core::MatchOutcome::PrizePick {
                eligible_positions,
                ..
            }) => Some(eligible_positions[0]),
            _ => None,
        };
        let ctx = CareerMatchContext {
            npc_id: "mick".into(),
            npc_name: "Mick".into(),
            region_idx: 0,
            played_indices: [0, 1, 2, 3, 4],
            tournament_round: None,
        };
        let res = settle_career_match(&mut profile, &state, prize_pos, ctx, &data).unwrap();
        // Winning at 100 cards must trigger PendingDiscard!
        let mut pending = res.expect("must require discard above 100 cards");
        assert!(pending.required_discards >= 1);
        assert!(!pending.can_confirm());
        for i in 0..pending.required_discards {
            pending.toggle_select(10 + i);
        }
        assert!(pending.can_confirm());
        pending.commit(&mut profile).unwrap();
        assert_eq!(profile.inventory.cards().len(), INVENTORY_CAP);
    }

    #[test]
    fn collector_breakdown_and_multi_copy_navigation_work() {
        let data = Data::load(None).expect("data");
        let mut profile = CareerProfile::new_career(&data, 99);
        let c1 = CardInstance {
            species_id: 0,
            arrows: Arrows(0b0000_0001),
            atk: 10,
            pdef: 10,
            mdef: 10,
            card_type: CardType::X,
        };
        let c2 = CardInstance {
            species_id: 0,
            arrows: Arrows(0b0000_0010),
            atk: 12,
            pdef: 12,
            mdef: 12,
            card_type: CardType::A,
        };
        profile.inventory.acquire(&[c1, c2], &[]).unwrap();
        let copies = profile.copies_of_species(0);
        assert!(copies.len() >= 3);

        let mut binder = BinderUi::default();
        binder.step_copy(1, copies.len());
        assert_eq!(binder.copy_cursor, 1);
        binder.step_copy(-2, copies.len());
        assert_eq!(binder.copy_cursor, copies.len() - 1);

        let bd = profile.collector_breakdown();
        assert_eq!(bd.species_points, (bd.unique_species as u16) * 10);
        assert_eq!(bd.arrow_points, (bd.unique_arrows as u16) * 5);
        assert!(bd.upgrade_points >= 3);
    }
}
