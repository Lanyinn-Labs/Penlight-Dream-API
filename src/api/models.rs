//! API response models and the mapping from decoded protobuf values into them.
//! Field shapes mirror GarupaSpeedTracker's `RankingUserRaw` and the
//! `MonthlyRankingBandoriRaw` and `EventRankingBandoriRaw` reports.

use std::collections::BTreeMap;

use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::Value;

// ============================================================================
// Skill master
// ============================================================================

/// Localized string (`jp` only).
#[derive(Debug, Clone, Serialize)]
pub struct LocalizedString {
    pub jp: String,
}

/// One level of a normalized skill.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillLevelInfo {
    pub skill_level: i64,
    pub duration: Option<f64>,
    pub description: LocalizedString,
}

/// A skill grouped across all of its levels.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillInfo {
    pub skill_id: i64,
    pub skill_type: String,
    pub simple_description: LocalizedString,
    pub levels: Vec<SkillLevelInfo>,
}

#[derive(Debug, Clone)]
struct SkillLevelCandidate {
    skill_level: i64,
    duration: Option<f64>,
    skill_name: String,
    description: String,
    skill_type: String,
}

/// Groups flat `(skillId, skillLevel)` rows by skill ID (last row wins on duplicates).
pub fn skill_list(root: &Value) -> Vec<SkillInfo> {
    let mut grouped: BTreeMap<i64, BTreeMap<i64, SkillLevelCandidate>> = BTreeMap::new();

    let Some(entries) = root.get("entries").and_then(Value::as_array) else {
        return Vec::new();
    };

    for entry in entries {
        let Some(skill_id) = entry.get("skillId").and_then(Value::as_i64).filter(|id| *id > 0) else {
            continue;
        };
        let Some(skill_level) = entry.get("skillLevel").and_then(Value::as_i64).filter(|level| *level > 0) else {
            continue;
        };

        let candidate = SkillLevelCandidate {
            skill_level,
            duration: entry.get("effectValue").and_then(Value::as_f64),
            skill_name: str_of(entry, "skillName"),
            description: str_of(entry, "description"),
            skill_type: str_of(entry, "skillType"),
        };
        grouped.entry(skill_id).or_default().insert(skill_level, candidate);
    }

    grouped
        .into_iter()
        .map(|(skill_id, levels)| {
            // The highest level is the closest equivalent to Bestdori's
            // simpleDescription. Fall back through lower levels if a string is
            // absent in an incomplete upstream row.
            let skill_type = levels
                .values()
                .rev()
                .find(|level| !level.skill_type.is_empty())
                .map(|level| level.skill_type.clone())
                .unwrap_or_default();
            let simple_description = levels
                .values()
                .rev()
                .find(|level| !level.skill_name.is_empty())
                .map(|level| level.skill_name.clone())
                .unwrap_or_default();
            let levels = levels
                .into_values()
                .map(|level| SkillLevelInfo {
                    skill_level: level.skill_level,
                    duration: level.duration,
                    description: LocalizedString { jp: level.description },
                })
                .collect();

            SkillInfo {
                skill_id,
                skill_type,
                simple_description: LocalizedString { jp: simple_description },
                levels,
            }
        })
        .collect()
}

// ============================================================================
// Ranking user
// ============================================================================

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RankingUser {
    pub uid: i64,
    pub name: String,
    pub introduction: String,
    pub rank: i64,
    pub sid: i64,
    pub strained: i64,
    pub degrees: Vec<i64>,
    pub tier: i64,
    pub point: i64,
}

fn i64_of(v: &Value, key: &str) -> i64 {
    v.get(key).and_then(Value::as_i64).unwrap_or(0)
}

fn str_of(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or("").to_string()
}

/// Normalizes a decoded ranking user and resolves its displayed card.
fn parse_user(v: &Value) -> RankingUser {
    let profile = v.get("userProfileSituation");
    let view_status = profile.and_then(|p| p.get("viewProfileSituationStatus")).and_then(Value::as_str);

    let (sid, strained) = if view_status == Some("profile_situation") {
        let sid = profile.map(|profile| i64_of(profile, "situationId")).unwrap_or(0);
        let strained = i64::from(profile.and_then(|profile| profile.get("illust")).and_then(Value::as_str) == Some("after_training"));
        (sid, strained)
    } else {
        let deck_leader = v.get("userDeck").and_then(|d| d.get("leader")).and_then(Value::as_i64).unwrap_or(0);
        if deck_leader > 0 {
            let leader_card = v
                .get("userSituationList")
                .and_then(|l| l.get("entries"))
                .and_then(Value::as_array)
                .and_then(|entries| entries.iter().find(|entry| i64_of(entry, "situationId") == deck_leader));
            let strained = i64::from(leader_card.and_then(|card| card.get("illust")).and_then(Value::as_str) == Some("after_training"));
            (deck_leader, strained)
        } else {
            (1, 0)
        }
    };

    let degrees = v
        .get("userProfileDegreeMap")
        .and_then(|m| m.get("entries"))
        .and_then(Value::as_array)
        .map(|entries| {
            entries
                .iter()
                .map(|entry| entry.get("value").map(|value| i64_of(value, "degreeId")).unwrap_or(0))
                .collect()
        })
        .unwrap_or_default();

    RankingUser {
        uid: i64_of(v, "userId"),
        name: str_of(v, "name"),
        introduction: str_of(v, "introduction"),
        rank: i64_of(v, "rankLevel"),
        sid,
        strained,
        degrees,
        tier: i64_of(v, "rank"),
        point: i64_of(v, "point"),
    }
}

/// Converts a ranking container with an `entries` array into users.
fn build_users(v: Option<&Value>) -> Vec<RankingUser> {
    v.and_then(|c| c.get("entries"))
        .and_then(Value::as_array)
        .map(|arr| arr.iter().map(parse_user).collect())
        .unwrap_or_default()
}

// ============================================================================
// Monthly ranking
// ============================================================================

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MonthlyRankingReport {
    pub monthly_ranking_point_near_users: Vec<RankingUser>,
    pub monthly_ranking_point_top_users: Vec<RankingUser>,
    pub monthly_ranking_point_border_users: Vec<RankingUser>,
}

pub fn monthly_ranking_report(root: &Value) -> MonthlyRankingReport {
    MonthlyRankingReport {
        monthly_ranking_point_near_users: build_users(root.get("monthlyRankingPointNearUsers")),
        monthly_ranking_point_top_users: build_users(root.get("monthlyRankingPointTopUsers")),
        monthly_ranking_point_border_users: build_users(root.get("monthlyRankingPointBorderUsers")),
    }
}

fn parse_entries<T: DeserializeOwned>(root: &Value) -> Vec<T> {
    root.get("entries")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(|e| T::deserialize(e).ok()).collect())
        .unwrap_or_default()
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MonthlyRankingReward {
    pub id: i64,
    pub monthly_ranking_id: i64,
    pub from_rank: i64,
    pub to_rank: i64,
    pub reward_type: String,
    pub reward_id: i64,
    pub reward_quantity: i64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MonthlyRankingGrade {
    pub id: i64,
    pub monthly_ranking_id: i64,
    pub grade_ahead_type: String,
    pub pt: i64,
    pub reward_type: String,
    pub reward_id: i64,
    pub reward_quantity: i64,
    pub ranking_threshold_flg: bool,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MonthlyRankingInfo {
    pub monthly_ranking_id: i64,
    pub monthly_ranking_name: String,
    pub asset_bundle_name: String,
    pub bgm_asset_bundle_name: String,
    pub bgm_file_name: String,
    pub start_at: i64,
    pub end_at: i64,
    pub enable_flg: bool,
    pub public_start_at: i64,
    pub public_end_at: i64,
    pub distribution_start_at: i64,
    pub distribution_end_at: i64,
    pub reception_end_at: i64,
    pub aggregate_end_at: i64,
    pub rewards: Vec<MonthlyRankingReward>,
    pub grades: Vec<MonthlyRankingGrade>,
}

pub fn monthly_ranking_list(root: &Value) -> Vec<MonthlyRankingInfo> {
    parse_entries(root)
}

// ============================================================================
// Event ranking
// ============================================================================

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MusicRanking {
    pub music_id: i64,
    pub score_top_users: Vec<RankingUser>,
    pub score_border_users: Vec<RankingUser>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EventRankingReport {
    pub event_type: String,
    pub event_point_top_users: Vec<RankingUser>,
    pub event_point_border_users: Vec<RankingUser>,
    pub music_rankings: Vec<MusicRanking>,
}

fn build_music_rankings(v: Option<&Value>) -> Vec<MusicRanking> {
    v.and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .map(|m| MusicRanking {
                    music_id: i64_of(m, "musicId"),
                    score_top_users: build_users(m.get("scoreTopUsers")),
                    score_border_users: build_users(m.get("scoreBorderUsers")),
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn event_ranking_report(root: &Value, event_type: &str) -> EventRankingReport {
    let music_rankings = match event_type {
        "medley" => vec![MusicRanking {
            music_id: 1,
            score_top_users: build_users(root.get("scoreTopUsers")),
            score_border_users: build_users(root.get("scoreBorderUsers")),
        }],
        "challenge" => build_music_rankings(root.get("challengeMusicRankings")),
        "versus" => build_music_rankings(root.get("versusMusicRankings")),
        _ => Vec::new(),
    };

    let (top, border) = match event_type {
        "medley" | "challenge" | "versus" => (root.get("eventPointTopUsers"), root.get("eventPointBorderUsers")),
        "live_try" | "team_live_festival" => (root.get("topUsers"), root.get("eventPointBorderUsers")),
        "mission_live" => (root.get("topUsers"), root.get("borderUsers")),
        "story" => (root.get("topUsers"), None),
        _ => (root.get("topUsers"), root.get("eventPointBorderUsers")),
    };

    EventRankingReport {
        event_type: event_type.to_string(),
        event_point_top_users: build_users(top),
        event_point_border_users: build_users(border),
        music_rankings,
    }
}

// ============================================================================
// Event master
// ============================================================================

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct EventPointReward {
    pub id: i64,
    pub event_id: i64,
    pub point: i64,
    pub reward_type: String,
    pub reward_id: i64,
    pub reward_quantity: i64,
    pub recommend_flg: bool,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct EventRankingReward {
    pub id: i64,
    pub event_id: i64,
    pub from_rank: i64,
    pub to_rank: i64,
    pub reward_type: String,
    pub reward_id: i64,
    pub reward_quantity: i64,
    pub recommend_flg: bool,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct EventInfo {
    pub event_id: i64,
    pub event_type: String,
    pub event_name: String,
    pub asset_bundle_name: String,
    pub start_at: i64,
    pub end_at: i64,
    pub enable_flg: bool,
    pub public_start_at: i64,
    pub public_end_at: i64,
    pub distribution_start_at: i64,
    pub distribution_end_at: i64,
    pub bgm_asset_bundle_name: String,
    pub bgm_file_name: String,
    pub aggregate_end_at: i64,
    pub event_exchanges_end_at: i64,
    pub reception_end_at: i64,
    pub previous_event_id: i64,
    pub point_rewards: Vec<EventPointReward>,
    pub ranking_rewards: Vec<EventRankingReward>,
}

pub fn event_list(root: &Value) -> Vec<EventInfo> {
    parse_entries(root)
}
