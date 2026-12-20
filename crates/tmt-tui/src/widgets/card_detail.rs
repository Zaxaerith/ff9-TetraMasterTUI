// SPDX-License-Identifier: GPL-3.0-only
//! Permanent high-resolution Card Inspector (`widgets/card_detail.rs`).
//!
//! Renders full `32×40` (L3) or `16×20` (L2) pixel art + species name + rarity stars +
//! public `PTDM` + `P/M/X/A` combat rule explanation.
//!
//! Strict anti-cheat invariant (Contract 2): NEVER reveals an opponent's unrevealed
//! hidden low-4-bit stat values — only displays public hex nibbles and battle-revealed values.

use crate::data::{Data, Locale, pick4};
use crate::renderer::halfblock::{CardBackdrop, CardFaceSpec, GraphicsMode, render_card_face};
use crate::renderer::sprite_loader::Sprites;
use crate::theme::ThemePalette;
use crate::widgets::{draw_text_clipped, render_ff9_panel};
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Modifier, Style},
};
use tmt_core::{Arrows, CardInstance, CardType, Owner, VisiblePlacedCard};

#[derive(Debug, Clone, Copy)]
pub enum InspectedCard {
    OwnHand(CardInstance, Owner),
    BoardCard(VisiblePlacedCard),
}

pub fn card_type_hint(card_type: CardType, locale: Locale) -> &'static str {
    match card_type {
        CardType::P => pick4(
            locale,
            "P 物理：以攻击力对抗敌方物防",
            "P 物理：以攻擊力對抗敵方物防",
            "P Physical: ATK vs target PDEF",
            "P 物理：攻撃力 vs 相手の物理防御",
        ),
        CardType::M => pick4(
            locale,
            "M 魔法：以攻击力对抗敌方魔防",
            "M 魔法：以攻擊力對抗敵方魔防",
            "M Magical: ATK vs target MDEF",
            "M 魔法：攻撃力 vs 相手の魔法防御",
        ),
        CardType::X => pick4(
            locale,
            "X 混合：攻击敌方物防/魔防较低项",
            "X 混合：攻擊敵方物防/魔防較低項",
            "X Flexible: ATK vs min(PDEF, MDEF)",
            "X 複合：相手の物防/魔防の低い方へ攻撃",
        ),
        CardType::A => pick4(
            locale,
            "A 突袭：自身最高值对抗敌方最低值",
            "A 突襲：自身最高值對抗敵方最低值",
            "A Assault: max(own) vs min(target)",
            "A 強襲：自身の最大値 vs 相手の最小値",
        ),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn render_card_inspector(
    buf: &mut Buffer,
    area: Rect,
    inspected: Option<InspectedCard>,
    data: &Data,
    sprites: &Sprites,
    locale: Locale,
    theme: &ThemePalette,
    graphics_mode: GraphicsMode,
) {
    if area.width < 12 || area.height < 6 {
        return;
    }

    let title = pick4(
        locale,
        "卡牌详情检视",
        "卡牌詳情檢視",
        "Card Inspector",
        "カード詳細",
    );
    let inner = render_ff9_panel(buf, area, Some(title), false, theme);
    if inner.width == 0 || inner.height == 0 {
        return;
    }

    let Some(card_info) = inspected else {
        draw_text_clipped(
            buf,
            inner,
            inner.x + 1,
            inner.y + inner.height / 2,
            pick4(
                locale,
                "选择手牌或按 [I] 检视棋盘卡牌",
                "選擇手牌或按 [I] 檢視棋盤卡牌",
                "Select a card or press [I] to inspect board",
                "手札選択または [I] で盤面カード確認",
            ),
            Style::default().fg(theme.text_dim).bg(theme.panel_bg),
        );
        return;
    };

    let (species_id, arrows, card_type, owner, code, battle_won) = match card_info {
        InspectedCard::OwnHand(c, owner) => (
            c.species_id,
            c.arrows,
            c.card_type,
            owner,
            c.display_code(),
            false,
        ),
        InspectedCard::BoardCard(placed) => {
            let vc = placed.card;
            let code = format!(
                "{}{}{}{}",
                vc.atk.hex_digit(),
                vc.card_type.as_char(),
                vc.pdef.hex_digit(),
                vc.mdef.hex_digit()
            );
            (
                vc.species_id,
                vc.arrows,
                vc.card_type,
                placed.owner,
                code,
                placed.battle_won,
            )
        }
    };

    let species = data.cards.get(species_id);
    let name = data.card_name(locale, species_id);
    let sprite = species.and_then(|s| sprites.card_or_fallback(species_id, &s.sprite_key));
    let rarity = species.map_or(1, |s| (s.rarity / 2).clamp(1, 5));
    let stars = "★".repeat(usize::from(rarity));

    // Reserve 4 rows at bottom for textual metadata; upper area renders centered high-res card face
    let text_rows: u16 = if inner.height >= 12 { 4 } else { 3 };
    let art_avail_h = inner.height.saturating_sub(text_rows);

    if art_avail_h >= 6 && inner.width >= 10 {
        let card_h = art_avail_h.min(20);
        let card_w = (card_h * 8 / 5).min(inner.width).max(10);
        let cx = inner.x + inner.width.saturating_sub(card_w) / 2;
        let cy = inner.y + art_avail_h.saturating_sub(card_h) / 2;
        let card_rect = Rect::new(cx, cy, card_w, card_h);
        render_card_face(
            buf,
            card_rect,
            &CardFaceSpec {
                sprite,
                backdrop: CardBackdrop::from_owner(owner),
                arrows,
                code: &code,
                label: name,
                owner: Some(owner),
                highlight_border: if battle_won {
                    Some(theme.arrow_gold)
                } else {
                    None
                },
                double_border: false,
                graphics_mode,
                squeeze: 1.0,
            },
            theme,
        );
    }

    let ty = inner.y + art_avail_h;
    draw_text_clipped(
        buf,
        inner,
        inner.x,
        ty,
        &format!("#{:03} {}  {}", species_id + 1, name, stars),
        Style::default()
            .fg(theme.select_fg)
            .bg(theme.panel_bg_alt)
            .add_modifier(Modifier::BOLD),
    );

    if ty + 1 < inner.y + inner.height {
        let arrow_count = arrows.0.count_ones();
        let meta = format!("PTDM: {code}  |  {arrow_count}↗");
        draw_text_clipped(
            buf,
            inner,
            inner.x,
            ty + 1,
            &meta,
            Style::default().fg(theme.accent).bg(theme.panel_bg_alt),
        );
    }

    if ty + 2 < inner.y + inner.height {
        draw_text_clipped(
            buf,
            inner,
            inner.x,
            ty + 2,
            card_type_hint(card_type, locale),
            Style::default().fg(theme.text_dim).bg(theme.panel_bg_alt),
        );
    }
}

/// Convenience helper for rendering a showcase card (e.g. Title Stage / Gallery).
#[allow(clippy::too_many_arguments)]
pub fn render_showcase_card(
    buf: &mut Buffer,
    area: Rect,
    species_id: u8,
    arrows: Arrows,
    code: &str,
    backdrop: CardBackdrop,
    owner: Option<Owner>,
    data: &Data,
    sprites: &Sprites,
    locale: Locale,
    theme: &ThemePalette,
    graphics_mode: GraphicsMode,
) {
    let species = data.cards.get(species_id);
    let sprite = species.and_then(|s| sprites.card_or_fallback(species_id, &s.sprite_key));
    let name = data.card_name(locale, species_id);
    render_card_face(
        buf,
        area,
        &CardFaceSpec {
            sprite,
            backdrop,
            arrows,
            code,
            label: name,
            owner,
            highlight_border: Some(theme.accent),
            double_border: true,
            graphics_mode,
            squeeze: 1.0,
        },
        theme,
    );
}
