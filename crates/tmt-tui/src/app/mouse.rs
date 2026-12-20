// SPDX-License-Identifier: GPL-3.0-only
//! Unified mouse hit-test registry (`app/mouse.rs`, Contract 5).

use crate::widgets::button_bar::HitRect;
use ratatui::layout::{Position, Rect};

#[derive(Debug, Clone)]
pub struct UiHitMap {
    pub title_items: Vec<HitRect>,
    pub title_lang_pill: Option<HitRect>,
    pub title_theme_pill: Option<HitRect>,
    pub hub_tabs: Vec<HitRect>,
    pub hub_items: Vec<HitRect>,
    pub setup_rows: Vec<HitRect>,
    pub settings_rows: Vec<HitRect>,
    pub footer_buttons: Vec<HitRect>,
    pub gallery_tabs: [HitRect; 3],
    pub gallery_items: Vec<(usize, HitRect)>,
    pub world_map_pins: [HitRect; 14],
    pub world_map_labels: [HitRect; 14],
    pub world_regions: Vec<HitRect>,
    pub world_subloc_tabs: Vec<HitRect>,
    pub world_npcs: Vec<HitRect>,
    pub deck_list: Vec<(usize, HitRect)>,
    pub deck_selected_slots: [HitRect; 5],
    pub discard_list: Vec<(usize, HitRect)>,
    pub binder_grid: [HitRect; 100],
    pub puzzles_list: Vec<(usize, HitRect)>,
    pub tutorial_list: Vec<(usize, HitRect)>,
    pub achievements_list: Vec<(usize, HitRect)>,
    pub workshop_board: [HitRect; 16],
    pub workshop_hands: [HitRect; 10],
    pub replay_list: Vec<(usize, HitRect)>,
    pub replay_timeline: Vec<(usize, HitRect)>,
    pub board_cells: [HitRect; 16],
    pub hand_slots: [HitRect; 5],
    pub prize_options: Vec<HitRect>,
    pub prize_buttons: Vec<HitRect>,
    pub modal_buttons: Vec<HitRect>,
}

impl Default for UiHitMap {
    fn default() -> Self {
        Self {
            title_items: Vec::new(),
            title_lang_pill: None,
            title_theme_pill: None,
            hub_tabs: Vec::new(),
            hub_items: Vec::new(),
            setup_rows: Vec::new(),
            settings_rows: Vec::new(),
            footer_buttons: Vec::new(),
            gallery_tabs: [Rect::default(); 3],
            gallery_items: Vec::new(),
            world_map_pins: [Rect::default(); 14],
            world_map_labels: [Rect::default(); 14],
            world_regions: Vec::new(),
            world_subloc_tabs: Vec::new(),
            world_npcs: Vec::new(),
            deck_list: Vec::new(),
            deck_selected_slots: [Rect::default(); 5],
            discard_list: Vec::new(),
            binder_grid: [Rect::default(); 100],
            puzzles_list: Vec::new(),
            tutorial_list: Vec::new(),
            achievements_list: Vec::new(),
            workshop_board: [Rect::default(); 16],
            workshop_hands: [Rect::default(); 10],
            replay_list: Vec::new(),
            replay_timeline: Vec::new(),
            board_cells: [Rect::default(); 16],
            hand_slots: [Rect::default(); 5],
            prize_options: Vec::new(),
            prize_buttons: Vec::new(),
            modal_buttons: Vec::new(),
        }
    }
}

impl UiHitMap {
    pub fn clear(&mut self) {
        self.title_items.clear();
        self.title_lang_pill = None;
        self.title_theme_pill = None;
        self.hub_tabs.clear();
        self.hub_items.clear();
        self.setup_rows.clear();
        self.settings_rows.clear();
        self.footer_buttons.clear();
        self.gallery_tabs = [Rect::default(); 3];
        self.gallery_items.clear();
        self.world_map_pins = [Rect::default(); 14];
        self.world_map_labels = [Rect::default(); 14];
        self.world_regions.clear();
        self.world_subloc_tabs.clear();
        self.world_npcs.clear();
        self.deck_list.clear();
        self.deck_selected_slots = [Rect::default(); 5];
        self.discard_list.clear();
        self.binder_grid = [Rect::default(); 100];
        self.puzzles_list.clear();
        self.tutorial_list.clear();
        self.achievements_list.clear();
        self.workshop_board = [Rect::default(); 16];
        self.workshop_hands = [Rect::default(); 10];
        self.replay_list.clear();
        self.replay_timeline.clear();
        self.board_cells = [Rect::default(); 16];
        self.hand_slots = [Rect::default(); 5];
        self.prize_options.clear();
        self.prize_buttons.clear();
        self.modal_buttons.clear();
    }

    pub fn board_cell_at(&self, pos: Position) -> Option<u8> {
        self.board_cells
            .iter()
            .position(|r| r.contains(pos))
            .map(|i| i as u8)
    }

    pub fn hand_slot_at(&self, pos: Position) -> Option<usize> {
        self.hand_slots.iter().position(|r| r.contains(pos))
    }

    pub fn binder_species_at(&self, pos: Position) -> Option<usize> {
        self.binder_grid.iter().position(|r| r.contains(pos))
    }

    pub fn world_map_region_at(&self, pos: Position) -> Option<usize> {
        self.world_map_pins
            .iter()
            .position(|r| r.width > 0 && r.contains(pos))
            .or_else(|| {
                self.world_map_labels
                    .iter()
                    .position(|r| r.width > 0 && r.contains(pos))
            })
    }
}
