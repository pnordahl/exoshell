//! Zero-dependency loader for `data/fighters/<slug>/fighter.yaml`.
//!
//! Runs strictly during test/match initialization — never inside the 60 FPS tick loop.

use std::fs;
use std::path::{Path, PathBuf};

/// Parsed combat move summary from `fighter.yaml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoveDefinition {
    /// Canonical move identifier (e.g. `"5_lp"`, `"arc_bolt"`, `"smelter_press"`).
    pub move_id: String,
    /// Optional stable numeric move ID (`>= 1000`).
    pub numeric_id: u32,
    /// Move category (`NORMAL`, `SPECIAL`, `OVERCLOCK_SPECIAL`, `THROW`, `SUPER_L1`, etc.).
    pub category: String,
    /// Input motion token (`5_LP`, `236_P`, `360_P`, `236236_P`, etc.).
    pub input_motion: String,
    /// Startup frames (`>= 1`).
    pub startup_frames: u16,
    /// Active frames.
    pub active_frames: u16,
    /// Recovery frames.
    pub recovery_frames: u16,
    /// Total frames (`startup + active + recovery`).
    pub total_frames: u16,
    /// Base damage on clean hit.
    pub damage: i32,
    /// Overclock cost in milli-cells (`0..=6000`).
    pub overclock_cost_millicells: u16,
    /// EXOSHELL cost in milli-stocks (`0..=3000`).
    pub override_cost_millistocks: u16,
    /// SFX cue name if present.
    pub sfx_cue: Option<String>,
}

/// Parsed top-level fighter definition from `data/fighters/<slug>/fighter.yaml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FighterDefinition {
    /// Contract schema version (must be `1`).
    pub contract_version: u32,
    /// Fighter slug (e.g. `"vex-09"`, `"kiln-4"`).
    pub fighter_id: String,
    /// Stable numeric ID (`1` = Vex-09, `3` = Kiln-4).
    pub numeric_id: u32,
    /// Display name.
    pub display_name: String,
    /// Archetype label.
    pub archetype: String,
    /// Maximum HP (`5000..=15000`).
    pub max_hp: i32,
    /// Forward walk speed per tick in Q16.16.
    pub forward_walk_fixed: i32,
    /// Backward walk speed per tick in Q16.16.
    pub back_walk_fixed: i32,
    /// Grounded jump arc duration (`42..=45`).
    pub jump_arc_frames: u16,
    /// AssetManifest lookup ID.
    pub asset_manifest_id: String,
    /// All parsed move definitions for this fighter.
    pub moves: Vec<MoveDefinition>,
}

impl FighterDefinition {
    /// Count moves matching a given category string (e.g. `"NORMAL"`, `"SPECIAL"`, `"THROW"`).
    pub fn count_category(&self, category: &str) -> usize {
        self.moves.iter().filter(|m| m.category == category).count()
    }
}

/// Locate the `data/fighters` directory relative to current working directory or `CARGO_MANIFEST_DIR`.
pub fn resolve_fighters_dir(explicit: Option<&Path>) -> Option<PathBuf> {
    if let Some(dir) = explicit {
        return dir.is_dir().then(|| dir.to_path_buf());
    }

    let candidates = [
        PathBuf::from("data/fighters"),
        PathBuf::from("../../data/fighters"),
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/fighters"),
    ];

    candidates.into_iter().find(|p| p.is_dir())
}

/// Load and parse `data/fighters/<slug>/fighter.yaml`.
pub fn load_fighter_yaml(fighters_dir: &Path, slug: &str) -> Result<FighterDefinition, String> {
    let path = fighters_dir.join(slug).join("fighter.yaml");
    let raw =
        fs::read_to_string(&path).map_err(|e| format!("failed to read {}: {e}", path.display()))?;
    parse_fighter_yaml(&raw, &path)
}

/// Parse fighter YAML text into a typed `FighterDefinition`.
pub fn parse_fighter_yaml(content: &str, path: &Path) -> Result<FighterDefinition, String> {
    let mut contract_version: Option<u32> = None;
    let mut fighter_id: Option<String> = None;
    let mut numeric_id: Option<u32> = None;
    let mut display_name: Option<String> = None;
    let mut archetype: Option<String> = None;
    let mut max_hp: Option<i32> = None;
    let mut forward_walk_fixed: Option<i32> = None;
    let mut back_walk_fixed: Option<i32> = None;
    let mut jump_arc_frames: Option<u16> = None;
    let mut asset_manifest_id: Option<String> = None;
    let mut moves: Vec<MoveDefinition> = Vec::new();

    let mut in_moves = false;
    let mut current_move: Option<MoveBuilder> = None;
    let mut move_item_indent: Option<usize> = None;

    for (line_idx, raw_line) in content.lines().enumerate() {
        let stripped = strip_yaml_comment(raw_line);
        if stripped.trim().is_empty() {
            continue;
        }
        let indent = stripped.len() - stripped.trim_start_matches(' ').len();
        let trimmed = stripped.trim_start_matches(' ');

        if indent == 0 {
            if let Some(builder) = current_move.take() {
                moves.push(builder.finish(path, line_idx + 1)?);
            }
            in_moves = false;
            move_item_indent = None;

            let Some((key, val)) = split_kv(trimmed) else {
                continue;
            };
            if key == "moves" && val.is_empty() {
                in_moves = true;
                continue;
            }
            match key {
                "contract_version" => {
                    contract_version = Some(parse_u32(val, key, path, line_idx + 1)?);
                }
                "fighter_id" => fighter_id = Some(unquote(val)),
                "numeric_id" => numeric_id = Some(parse_u32(val, key, path, line_idx + 1)?),
                "display_name" => display_name = Some(unquote(val)),
                "archetype" => archetype = Some(unquote(val)),
                "max_hp" => max_hp = Some(parse_i32(val, key, path, line_idx + 1)?),
                "forward_walk_fixed" => {
                    forward_walk_fixed = Some(parse_i32(val, key, path, line_idx + 1)?);
                }
                "back_walk_fixed" => {
                    back_walk_fixed = Some(parse_i32(val, key, path, line_idx + 1)?);
                }
                "jump_arc_frames" => {
                    jump_arc_frames = Some(parse_u16(val, key, path, line_idx + 1)?);
                }
                "asset_manifest_id" => asset_manifest_id = Some(unquote(val)),
                _ => {}
            }
            continue;
        }

        if !in_moves {
            continue;
        }

        // Detect start of a new move item (`  - move_id: ...`).
        if let Some(after_dash) = trimmed.strip_prefix("- ") {
            let is_top_move_item = match move_item_indent {
                None => {
                    move_item_indent = Some(indent);
                    true
                }
                Some(mi) => indent == mi,
            };

            if is_top_move_item {
                if let Some(builder) = current_move.take() {
                    moves.push(builder.finish(path, line_idx + 1)?);
                }
                let mut builder = MoveBuilder::default();
                if let Some((k, v)) = split_kv(after_dash.trim_start()) {
                    builder.apply_field(k, v, path, line_idx + 1)?;
                }
                current_move = Some(builder);
            }
            continue;
        }

        // Direct fields of the active move sit at `move_item_indent + 2`.
        if let (Some(mi), Some(builder)) = (move_item_indent, current_move.as_mut())
            && indent == mi + 2
            && let Some((k, v)) = split_kv(trimmed)
        {
            builder.apply_field(k, v, path, line_idx + 1)?;
        }
    }

    if let Some(builder) = current_move.take() {
        moves.push(builder.finish(path, content.lines().count())?);
    }

    let def = FighterDefinition {
        contract_version: contract_version
            .ok_or_else(|| format!("{}: missing contract_version", path.display()))?,
        fighter_id: fighter_id.ok_or_else(|| format!("{}: missing fighter_id", path.display()))?,
        numeric_id: numeric_id.ok_or_else(|| format!("{}: missing numeric_id", path.display()))?,
        display_name: display_name
            .ok_or_else(|| format!("{}: missing display_name", path.display()))?,
        archetype: archetype.ok_or_else(|| format!("{}: missing archetype", path.display()))?,
        max_hp: max_hp.ok_or_else(|| format!("{}: missing max_hp", path.display()))?,
        forward_walk_fixed: forward_walk_fixed
            .ok_or_else(|| format!("{}: missing forward_walk_fixed", path.display()))?,
        back_walk_fixed: back_walk_fixed
            .ok_or_else(|| format!("{}: missing back_walk_fixed", path.display()))?,
        jump_arc_frames: jump_arc_frames
            .ok_or_else(|| format!("{}: missing jump_arc_frames", path.display()))?,
        asset_manifest_id: asset_manifest_id
            .ok_or_else(|| format!("{}: missing asset_manifest_id", path.display()))?,
        moves,
    };

    if def.contract_version != 1 {
        return Err(format!(
            "{}: unsupported contract_version {}",
            path.display(),
            def.contract_version
        ));
    }
    if !(42..=45).contains(&def.jump_arc_frames) {
        return Err(format!(
            "{}: jump_arc_frames {} outside 42..=45",
            path.display(),
            def.jump_arc_frames
        ));
    }
    if def.moves.is_empty() {
        return Err(format!("{}: fighter has zero moves", path.display()));
    }

    Ok(def)
}

#[derive(Default)]
struct MoveBuilder {
    move_id: Option<String>,
    numeric_id: u32,
    category: Option<String>,
    input_motion: Option<String>,
    startup_frames: Option<u16>,
    active_frames: Option<u16>,
    recovery_frames: Option<u16>,
    total_frames: Option<u16>,
    damage: Option<i32>,
    overclock_cost_millicells: u16,
    override_cost_millistocks: u16,
    sfx_cue: Option<String>,
}

impl MoveBuilder {
    fn apply_field(
        &mut self,
        key: &str,
        val: &str,
        path: &Path,
        line_no: usize,
    ) -> Result<(), String> {
        if val.is_empty() {
            return Ok(());
        }
        match key {
            "move_id" => self.move_id = Some(unquote(val)),
            "numeric_id" => self.numeric_id = parse_u32(val, key, path, line_no)?,
            "category" => self.category = Some(unquote(val)),
            "input_motion" => self.input_motion = Some(unquote(val)),
            "startup_frames" => self.startup_frames = Some(parse_u16(val, key, path, line_no)?),
            "active_frames" => self.active_frames = Some(parse_u16(val, key, path, line_no)?),
            "recovery_frames" => self.recovery_frames = Some(parse_u16(val, key, path, line_no)?),
            "total_frames" => self.total_frames = Some(parse_u16(val, key, path, line_no)?),
            "damage" => self.damage = Some(parse_i32(val, key, path, line_no)?),
            "overclock_cost_millicells" => {
                self.overclock_cost_millicells = parse_u16(val, key, path, line_no)?;
            }
            "override_cost_millistocks" => {
                self.override_cost_millistocks = parse_u16(val, key, path, line_no)?;
            }
            "sfx_cue" => self.sfx_cue = Some(unquote(val)),
            _ => {}
        }
        Ok(())
    }

    fn finish(self, path: &Path, line_no: usize) -> Result<MoveDefinition, String> {
        let move_id = self
            .move_id
            .ok_or_else(|| format!("{}:{}: move missing move_id", path.display(), line_no))?;
        let startup = self.startup_frames.ok_or_else(|| {
            format!(
                "{}: move '{move_id}' missing startup_frames",
                path.display()
            )
        })?;
        let active = self
            .active_frames
            .ok_or_else(|| format!("{}: move '{move_id}' missing active_frames", path.display()))?;
        let recovery = self.recovery_frames.ok_or_else(|| {
            format!(
                "{}: move '{move_id}' missing recovery_frames",
                path.display()
            )
        })?;
        let total = self
            .total_frames
            .ok_or_else(|| format!("{}: move '{move_id}' missing total_frames", path.display()))?;

        if startup.saturating_add(active).saturating_add(recovery) != total {
            return Err(format!(
                "{}: move '{move_id}' frame sum mismatch ({startup}+{active}+{recovery} != {total})",
                path.display()
            ));
        }

        Ok(MoveDefinition {
            move_id,
            numeric_id: self.numeric_id,
            category: self.category.unwrap_or_else(|| String::from("NORMAL")),
            input_motion: self.input_motion.unwrap_or_else(|| String::from("NONE")),
            startup_frames: startup,
            active_frames: active,
            recovery_frames: recovery,
            total_frames: total,
            damage: self.damage.unwrap_or(0),
            overclock_cost_millicells: self.overclock_cost_millicells,
            override_cost_millistocks: self.override_cost_millistocks,
            sfx_cue: self.sfx_cue,
        })
    }
}

fn strip_yaml_comment(line: &str) -> &str {
    let mut in_quote: Option<char> = None;
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' && in_quote == Some('"') {
            escaped = true;
            continue;
        }
        if ch == '"' || ch == '\'' {
            if in_quote.is_none() {
                in_quote = Some(ch);
            } else if in_quote == Some(ch) {
                in_quote = None;
            }
        } else if ch == '#' && in_quote.is_none() {
            return line[..idx].trim_end();
        }
    }
    line.trim_end()
}

fn split_kv(s: &str) -> Option<(&str, &str)> {
    let (k, v) = s.split_once(':')?;
    Some((k.trim(), v.trim()))
}

fn unquote(raw: &str) -> String {
    let s = raw.trim();
    if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        s[1..s.len() - 1]
            .replace("\\\"", "\"")
            .replace("\\\\", "\\")
    } else if s.len() >= 2 && s.starts_with('\'') && s.ends_with('\'') {
        s[1..s.len() - 1].replace("''", "'")
    } else {
        s.to_string()
    }
}

fn parse_u32(val: &str, key: &str, path: &Path, line_no: usize) -> Result<u32, String> {
    val.parse::<u32>().map_err(|_| {
        format!(
            "{}:{}: invalid u32 for {key}: '{val}'",
            path.display(),
            line_no
        )
    })
}

fn parse_u16(val: &str, key: &str, path: &Path, line_no: usize) -> Result<u16, String> {
    val.parse::<u16>().map_err(|_| {
        format!(
            "{}:{}: invalid u16 for {key}: '{val}'",
            path.display(),
            line_no
        )
    })
}

fn parse_i32(val: &str, key: &str, path: &Path, line_no: usize) -> Result<i32, String> {
    val.parse::<i32>().map_err(|_| {
        format!(
            "{}:{}: invalid i32 for {key}: '{val}'",
            path.display(),
            line_no
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_vex09_and_kiln4_from_repo() {
        let dir = resolve_fighters_dir(None).expect("data/fighters must exist");
        let vex = load_fighter_yaml(&dir, "vex-09").expect("vex-09 yaml");
        let kiln = load_fighter_yaml(&dir, "kiln-4").expect("kiln-4 yaml");

        assert_eq!(vex.numeric_id, 1);
        assert_eq!(vex.contract_version, 1);
        assert!((42..=45).contains(&vex.jump_arc_frames));
        assert!(!vex.moves.is_empty());

        assert_eq!(kiln.numeric_id, 3);
        assert_eq!(kiln.contract_version, 1);
        assert!((42..=45).contains(&kiln.jump_arc_frames));
        assert!(!kiln.moves.is_empty());
    }

    #[test]
    fn rejects_frame_sum_mismatch() {
        let bad = r#"
contract_version: 1
fighter_id: test-bot
numeric_id: 9
display_name: "Test Bot"
archetype: "Test"
max_hp: 10000
forward_walk_fixed: 3000
back_walk_fixed: 2000
jump_arc_frames: 44
asset_manifest_id: "test-bot"
moves:
  - move_id: broken_jab
    numeric_id: 9001
    category: NORMAL
    input_motion: 5_LP
    startup_frames: 4
    active_frames: 3
    recovery_frames: 7
    total_frames: 99
    damage: 300
"#;
        let err = parse_fighter_yaml(bad, Path::new("broken.yaml"))
            .expect_err("must reject mismatched frame sum");
        assert!(err.contains("frame sum mismatch"));
    }
}
