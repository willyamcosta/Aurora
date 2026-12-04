//! A game's achievements as the app shows them: Steam's schema for the game
//! joined with one player's unlocks and progress.

use std::collections::HashMap;

use model::{AchievementProgress, AppId};
use proto::c_player_get_game_achievements_response::Achievement as SchemaEntry;
use proto::c_player_get_user_achievements_response::Achievement as PlayerEntry;
use proto::{CPlayerGetUserAchievementsResponse, EAchievementProgressType};

/// One player's achievements by `internal_key`, locked ones included (they
/// carry the progress).
pub(crate) fn by_key(player: &CPlayerGetUserAchievementsResponse) -> HashMap<u32, PlayerEntry> {
    player.achievements.iter().map(|a| (a.internal_key(), a.clone())).collect()
}

/// The shown list: archived achievements left out, Steam's order kept.
pub(crate) fn build(app_id: AppId, schema: &[SchemaEntry], player: &HashMap<u32, PlayerEntry>) -> Vec<model::Achievement> {
    schema.iter().filter(|a| !a.archived()).map(|a| convert(app_id, a, player.get(&a.internal_key()))).collect()
}

pub(crate) fn convert(app_id: AppId, a: &SchemaEntry, mine: Option<&PlayerEntry>) -> model::Achievement {
    let unlocked = mine.is_some_and(|m| m.unlocked());
    model::Achievement {
        name: a.localized_name().to_string(),
        description: a.localized_desc().to_string(),
        icon: image(app_id, a.icon()),
        icon_gray: image(app_id, a.icon_gray()),
        hidden: a.hidden(),
        unlocked,
        unlock_time: if unlocked { mine.map_or(0, |m| m.unlock_time() as u64) } else { 0 },
        global_percent: a.player_percent_unlocked().parse().unwrap_or(0.0),
        progress: mine.filter(|_| !unlocked).and_then(|m| progress(a, m)),
    }
}

fn progress(a: &SchemaEntry, mine: &PlayerEntry) -> Option<AchievementProgress> {
    match a.progress_type() {
        EAchievementProgressType::KEAchievementProgressTypeInt => {
            AchievementProgress::new(mine.progress_int().into(), a.min_progress_int().into(), a.max_progress_int().into())
        }
        EAchievementProgressType::KEAchievementProgressTypeFloat => {
            AchievementProgress::new(mine.progress_float().into(), a.min_progress_float().into(), a.max_progress_float().into())
        }
        EAchievementProgressType::KEAchievementProgressTypeInvalid => None,
    }
}

fn image(app_id: AppId, file: &str) -> String {
    if file.is_empty() {
        return String::new();
    }
    format!("https://cdn.akamai.steamstatic.com/steamcommunity/public/images/apps/{app_id}/{file}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counted(kind: EAchievementProgressType, max: i32) -> SchemaEntry {
        SchemaEntry {
            internal_key: Some(7),
            localized_name: Some("Veteran".into()),
            progress_type: Some(kind as i32),
            min_progress_int: Some(0),
            max_progress_int: Some(max),
            ..Default::default()
        }
    }

    fn mine(unlocked: bool, progress: i32) -> PlayerEntry {
        PlayerEntry { internal_key: Some(7), unlocked: Some(unlocked), unlock_time: Some(if unlocked { 1_700_000_000 } else { 0 }), progress_int: Some(progress), ..Default::default() }
    }

    #[test]
    fn a_locked_counted_achievement_shows_how_far_you_are() {
        let a = convert(1, &counted(EAchievementProgressType::KEAchievementProgressTypeInt, 100), Some(&mine(false, 1)));
        assert!(!a.unlocked);
        assert_eq!(a.progress.map(|p| p.label()).as_deref(), Some("1 / 100"));
    }

    #[test]
    fn float_progress_uses_the_float_range() {
        let schema = SchemaEntry {
            progress_type: Some(EAchievementProgressType::KEAchievementProgressTypeFloat as i32),
            min_progress_float: Some(0.0),
            max_progress_float: Some(42.0),
            ..Default::default()
        };
        let player = PlayerEntry { progress_float: Some(10.5), ..Default::default() };
        assert_eq!(convert(1, &schema, Some(&player)).progress.map(|p| p.label()).as_deref(), Some("10.5 / 42"));
    }

    #[test]
    fn unlocked_or_uncounted_achievements_have_no_progress() {
        let done = convert(1, &counted(EAchievementProgressType::KEAchievementProgressTypeInt, 100), Some(&mine(true, 100)));
        assert!(done.unlocked && done.unlock_time > 0 && done.progress.is_none());
        let plain = convert(1, &counted(EAchievementProgressType::KEAchievementProgressTypeInvalid, 0), Some(&mine(false, 0)));
        assert!(plain.progress.is_none());
        let unknown_player = convert(1, &counted(EAchievementProgressType::KEAchievementProgressTypeInt, 100), None);
        assert!(!unknown_player.unlocked && unknown_player.progress.is_none());
    }

    #[test]
    fn archived_achievements_are_left_out() {
        let schema = [SchemaEntry { internal_key: Some(1), ..Default::default() }, SchemaEntry { internal_key: Some(2), archived: Some(true), ..Default::default() }];
        assert_eq!(build(1, &schema, &HashMap::new()).len(), 1);
    }
}
