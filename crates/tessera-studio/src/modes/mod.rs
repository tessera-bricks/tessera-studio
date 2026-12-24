//! The modes of the studio, one per screen.

pub mod compare;
pub mod edit;
pub mod notice;
pub mod part;
pub mod view;

use crate::shell::ModeId;

/// Whether `name` is a part (`.dat`): a part has no steps, no animation and no instructions, so only
/// the editor is offered for it.
pub fn is_part_file(name: &str) -> bool {
    std::path::Path::new(name).extension().is_some_and(|e| e.eq_ignore_ascii_case("dat"))
}

/// The mode to start in: the one asked for (`?mode=`), else the viewer, or the editor when there is
/// nothing to look at. A part always opens in the editor, the only mode it has.
pub fn first_mode(asked: Option<&str>, has_model: bool, is_part: bool) -> ModeId {
    if is_part {
        return ModeId::Edit;
    }
    asked.and_then(ModeId::parse).unwrap_or(if has_model { ModeId::Viewer } else { ModeId::Edit })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dat_file_is_a_part_whatever_its_case() {
        assert!(is_part_file("parts/3001.dat") && is_part_file("X.DAT"));
        assert!(!is_part_file("car.ldr") && !is_part_file("car.mpd") && !is_part_file("dat"));
    }

    #[test]
    fn the_first_mode_follows_the_address_then_whether_there_is_a_model() {
        assert_eq!(first_mode(Some("animate"), false, false), ModeId::Viewer);
        assert_eq!(first_mode(Some("NOTICE"), true, false), ModeId::Notice);
        assert_eq!(first_mode(None, true, false), ModeId::Viewer);
        assert_eq!(first_mode(None, false, false), ModeId::Edit);
        assert_eq!(first_mode(Some("nonsense"), true, false), ModeId::Viewer);
    }

    #[test]
    fn a_part_only_opens_in_the_editor() {
        assert_eq!(first_mode(None, true, true), ModeId::Edit);
        assert_eq!(first_mode(Some("notice"), true, true), ModeId::Edit);
    }
}
