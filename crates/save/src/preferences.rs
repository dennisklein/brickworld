//! The preferences as JSON text (G-24).
//!
//! The reader accepts a text in which a value is missing or not correct: it uses the
//! default for that value. Thus a new setting needs no new storage key.
//! `GameState::apply_preferences` keeps each value in its permitted range.

use brick_core::colors::ColorId;
use brick_core::state::{Preferences, Settings, ToolId};
use serde_json::{Value, json};

fn tool_name(tool: ToolId) -> &'static str {
    match tool {
        ToolId::Terrain => "terrain",
        ToolId::Brick => "brick",
        ToolId::Paint => "paint",
        ToolId::Delete => "delete",
    }
}

fn tool(value: &Value) -> Option<ToolId> {
    ToolId::ALL.into_iter().find(|tool| value.as_str() == Some(tool_name(*tool)))
}

/// Makes the text for the browser storage.
pub fn to_json(preferences: &Preferences) -> String {
    // No `..`: the compiler finds a new setting that is not here.
    let Preferences { settings, tool, build_tool, tile_mode, part, color, recent_parts } =
        preferences;
    let Settings {
        render_distance,
        block_seams,
        alternating_colors,
        night_sky,
        volume,
        mouse_sensitivity,
    } = settings;
    json!({
        "settings": {
            "render_distance": render_distance,
            "block_seams": block_seams,
            "alternating_colors": alternating_colors,
            "night_sky": night_sky,
            "volume": volume,
            "mouse_sensitivity": mouse_sensitivity,
        },
        "tool": tool_name(*tool),
        "build_tool": tool_name(*build_tool),
        "tile_mode": tile_mode,
        "part": part,
        "color": color.index(),
        "recent_parts": recent_parts,
    })
    .to_string()
}

/// Reads the text of the browser storage. `None` if it is not JSON.
pub fn from_json(text: &str) -> Option<Preferences> {
    let json: Value = serde_json::from_str(text).ok()?;
    let settings = &json["settings"];
    let default = Settings::default();
    let flag = |name: &str, default: bool| settings[name].as_bool().unwrap_or(default);
    let number = |name: &str, default: f32| settings[name].as_f64().map_or(default, |v| v as f32);
    let text = |value: &Value| value.as_str().map(str::to_string);
    let distance = settings["render_distance"].as_u64().and_then(|v| v.try_into().ok());
    let color = json["color"].as_u64().and_then(|v| ColorId::new(v.try_into().ok()?));
    Some(Preferences {
        settings: Settings {
            render_distance: distance.unwrap_or(default.render_distance),
            block_seams: flag("block_seams", default.block_seams),
            alternating_colors: flag("alternating_colors", default.alternating_colors),
            night_sky: flag("night_sky", default.night_sky),
            volume: number("volume", default.volume),
            mouse_sensitivity: number("mouse_sensitivity", default.mouse_sensitivity),
        },
        tool: tool(&json["tool"]).unwrap_or(ToolId::Terrain),
        build_tool: tool(&json["build_tool"]).unwrap_or(ToolId::Terrain),
        tile_mode: json["tile_mode"].as_bool().unwrap_or(false),
        part: text(&json["part"]),
        color: color.unwrap_or(ColorId::RED),
        recent_parts: json["recent_parts"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(text)
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use brick_core::pack::BrickPack;
    use brick_core::state::GameState;

    #[test]
    fn g_24_the_text_keeps_all_preferences_with_the_sky_of_c_05() {
        let preferences = Preferences {
            settings: Settings {
                render_distance: 13,
                block_seams: true,
                alternating_colors: true,
                night_sky: true,
                volume: 0.3,
                mouse_sensitivity: 1.7,
            },
            tool: ToolId::Paint,
            build_tool: ToolId::Brick,
            tile_mode: true,
            part: Some("3001".into()),
            color: ColorId::TRANS_NEON_ORANGE,
            recent_parts: vec!["3001".into(), "a \"b\"".into()],
        };
        assert_eq!(from_json(&to_json(&preferences)), Some(preferences));
    }

    #[test]
    fn g_24_a_value_that_is_missing_or_wrong_gets_its_default() {
        let default = GameState::default().preferences(&BrickPack::default());
        assert_eq!(from_json("{}"), Some(default.clone()));
        let wrong = r#"{"settings":{"volume":"loud","render_distance":-4},"color":300,"tool":"saw",
            "part":5,"recent_parts":[1,"3001"]}"#;
        let expected = Preferences { recent_parts: vec!["3001".into()], ..default };
        assert_eq!(from_json(wrong), Some(expected));
        assert_eq!(from_json("not json"), None);
    }
}
