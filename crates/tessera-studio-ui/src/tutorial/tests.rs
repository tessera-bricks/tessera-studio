use super::check::{Baseline, Condition, Snapshot};
use super::pack::{Pack, PackError};
use super::player::{Phase, Player};
use crate::shell::ModeId;
use std::collections::HashMap;
use std::sync::Arc;

fn files(extra: &[(&str, &str)]) -> HashMap<String, Vec<u8>> {
    let mut m: HashMap<String, Vec<u8>> = HashMap::new();
    m.insert("tutorial.toml".into(), b"id = \"t\"\nversion = \"1.0.0\"\nformat = 1\ntitle = \"title\"\nsummary = \"sum\"\n[[chapter]]\nid = \"c1\"\nfile = \"chapters/c1.toml\"\ntitle = \"c1\"\nmode = \"edit\"\n".to_vec());
    m.insert("chapters/c1.toml".into(), b"[[step]]\nid = \"a\"\ntitle = \"a.t\"\ntext = \"a.x\"\ncheck = [{ part_added = \"3020\" }]\n[[step]]\nid = \"b\"\ntitle = \"b.t\"\ntext = \"b.x\"\nhint = \"b.h\"\ncheck = [{ label = \"b.l\", selected = 1 }, { key_pressed = \"R\" }]\n".to_vec());
    m.insert("locales/en.txt".into(), b"title = T\nsum = S\nc1 = C1\na.t = A\na.x = ax\nb.t = B\nb.x = bx\nb.h = bh\nb.l = bl\n".to_vec());
    for (k, v) in extra {
        m.insert(k.to_string(), v.as_bytes().to_vec());
    }
    m
}

fn load(m: &HashMap<String, Vec<u8>>) -> Result<Pack, PackError> {
    Pack::load(&|p| m.get(p).cloned(), "0.1.0")
}

fn snap(placed: &[(&str, usize)]) -> Snapshot {
    Snapshot { mode: Some(ModeId::Edit), placed: placed.iter().map(|(k, v)| (k.to_string(), *v)).collect(), ..Default::default() }
}

#[test]
fn the_bundled_sandbox_is_a_valid_pack() {
    let packs = Pack::bundled();
    assert_eq!(packs.len(), 1, "the sandbox pack must load");
    let p = &packs[0];
    assert_eq!(p.manifest.id, "bac-a-sable-technic");
    assert_eq!(p.chapters.len(), 6);
    assert_eq!(p.step_count(), 37);
    assert!(p.model.as_ref().is_some_and(|(n, b)| n == "model.mpd" && !b.is_empty()));
    // a step either has no condition (read, then Next) or only ones the studio knows
    for c in &p.chapters {
        for s in &c.steps {
            assert!(s.checks.iter().all(|k| k.condition != Condition::Unknown), "{}/{}", c.id, s.id);
        }
    }
    // both languages exist and say the same things
    assert_ne!(p.text_in("fr", "ch2.plate.title"), p.text_in("en", "ch2.plate.title"));
}

#[test]
fn the_texts_of_both_languages_have_the_same_keys() {
    let en = include_str!("../../assets/tutorials/bac-a-sable-technic/locales/en.txt");
    let fr = include_str!("../../assets/tutorials/bac-a-sable-technic/locales/fr.txt");
    let keys = |t: &str| -> Vec<String> { let mut v: Vec<String> = t.lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#')).filter_map(|l| l.split_once('=').map(|(k, _)| k.trim().to_string())).collect(); v.sort(); v };
    assert_eq!(keys(en), keys(fr));
}

#[test]
fn a_pack_is_read_and_its_conditions_are_known() {
    let p = load(&files(&[])).unwrap();
    assert_eq!(p.chapters[0].steps.len(), 2);
    assert_eq!(p.chapters[0].steps[0].checks[0].condition, Condition::PartAdded { part: "3020".into(), min: 1 });
    assert_eq!(p.text_in("fr", "a.t"), "A", "a language the pack lacks falls back to English");
    assert_eq!(p.text_in("en", "nothing"), "nothing", "a missing text shows its key");
}

#[test]
fn a_pack_that_is_wrong_says_why() {
    // a file missing
    let mut m = files(&[]);
    m.remove("chapters/c1.toml");
    assert_eq!(load(&m).unwrap_err(), PackError::Missing("chapters/c1.toml".into()));
    // a format from the future
    let m = files(&[("tutorial.toml", "id = \"t\"\nversion = \"1\"\nformat = 2\ntitle = \"a\"\nsummary = \"b\"\n[[chapter]]\nid = \"c1\"\nfile = \"chapters/c1.toml\"\ntitle = \"c1\"\nmode = \"edit\"\n")]);
    assert_eq!(load(&m).unwrap_err(), PackError::Format(2));
    // a text the English catalogue lacks
    let m = files(&[("locales/en.txt", "title = T\nsum = S\nc1 = C1\n")]);
    assert!(matches!(load(&m).unwrap_err(), PackError::Invalid(e) if e.contains("a.t")));
    // a path out of the pack
    let m = files(&[("tutorial.toml", "id = \"t\"\nversion = \"1\"\nformat = 1\ntitle = \"a\"\nsummary = \"b\"\n[[chapter]]\nid = \"c1\"\nfile = \"../c1.toml\"\ntitle = \"c1\"\nmode = \"edit\"\n")]);
    assert!(matches!(load(&m).unwrap_err(), PackError::Invalid(e) if e.contains("unsafe")));
    // a pack that needs a newer Tessera
    let m = files(&[("tutorial.toml", "id = \"t\"\nversion = \"1\"\nformat = 1\nrequires = \"9.0.0\"\ntitle = \"a\"\nsummary = \"b\"\n[[chapter]]\nid = \"c1\"\nfile = \"chapters/c1.toml\"\ntitle = \"c1\"\nmode = \"edit\"\n")]);
    assert_eq!(load(&m).unwrap_err(), PackError::TooNew("9.0.0".into()));
    // not even TOML
    let m = files(&[("chapters/c1.toml", "[[step\n")]);
    assert!(matches!(load(&m).unwrap_err(), PackError::Toml(..)));
}

#[test]
fn a_condition_of_a_newer_version_leaves_the_step_by_hand() {
    let m = files(&[("chapters/c1.toml", "[[step]]\nid = \"a\"\ntitle = \"a.t\"\ntext = \"a.x\"\nmanual = false\ncheck = [{ telepathy = true }]\n")]);
    let p = load(&m).unwrap();
    assert_eq!(p.chapters[0].steps[0].checks[0].condition, Condition::Unknown);
    assert!(p.chapters[0].steps[0].manual, "an unknown condition makes the step manual whatever the file says");
}

#[test]
fn conditions_look_at_the_snapshot_and_at_where_the_step_began() {
    let base = Baseline::of(&snap(&[("3020.dat", 1)]));
    let added = Condition::PartAdded { part: "3020".into(), min: 1 };
    assert!(!added.holds(&snap(&[("3020.dat", 1)]), &base), "the plate that was already there does not count");
    assert!(added.holds(&snap(&[("3020.dat", 2)]), &base));
    assert!(Condition::PartCount { part: "3020.DAT".into(), min: 2 }.holds(&snap(&[("3020.dat", 2)]), &base), "part names are compared without case or .dat");
    let mut s = snap(&[]);
    s.selected = vec!["3701.dat".into()];
    assert!(Condition::Selected(1).holds(&s, &base));
    assert!(Condition::SelectedPart("3701".into()).holds(&s, &base));
    assert!(!Condition::Selected(2).holds(&s, &base));
    s.keys = vec!["r".into()];
    assert!(Condition::KeyPressed("R".into()).holds(&s, &base));
    assert!(Condition::Mode(ModeId::Edit).holds(&s, &base));
    assert!(!Condition::Mode(ModeId::Notice).holds(&s, &base));
    assert!(!Condition::Unknown.holds(&s, &base));
}

#[test]
fn the_player_walks_the_steps_validates_and_finishes_the_chapter() {
    let p = Arc::new(load(&files(&[])).unwrap());
    let mut pl = Player::new(p);
    pl.update(&snap(&[("3020.dat", 1)]), 0.1);
    assert_eq!(pl.phase(), Phase::Waiting, "the plate that was there at the start of the step is not an addition");
    pl.update(&snap(&[("3020.dat", 2)]), 0.1);
    assert_eq!(pl.phase(), Phase::Done);
    // an undo does not take the validation back
    pl.update(&snap(&[("3020.dat", 1)]), 0.1);
    assert_eq!(pl.phase(), Phase::Done);
    pl.next();
    assert_eq!(pl.step, 1);
    assert!(!pl.ready());
    pl.open_hint();
    assert_eq!(pl.phase(), Phase::Hint);
    let mut s = snap(&[]);
    s.selected = vec!["x.dat".into()];
    s.keys = vec!["R".into()];
    pl.update(&s, 0.1);
    assert!(pl.is_done(0) && pl.is_done(1) && pl.ready());
    pl.next();
    let sum = pl.finished.expect("the last step ends the chapter");
    assert_eq!((sum.steps, sum.hints), (2, 1));
    assert!(sum.seconds > 0.3);
    assert_eq!(pl.next_chapter(), None);
    pl.start_chapter(0);
    assert!(pl.finished.is_none() && pl.step == 0);
}

#[test]
fn skipping_and_going_back_are_always_possible() {
    let p = Arc::new(load(&files(&[])).unwrap());
    let mut pl = Player::new(p);
    pl.skip();
    assert_eq!(pl.step, 1);
    pl.previous();
    assert_eq!(pl.step, 0);
    pl.previous();
    assert_eq!(pl.step, 0, "nothing before the first step");
}

#[test]
fn every_anchor_a_bundled_step_points_at_is_declared() {
    for p in Pack::bundled() {
        for c in &p.chapters {
            for s in &c.steps {
                for name in s.focus.iter().chain(s.bubble.iter().map(|b| &b.anchor)) {
                    assert!(super::anchors::is_known(name), "{}/{} points at {name}, which no control declares", c.id, s.id);
                }
            }
        }
    }
}

#[test]
fn a_step_can_carry_a_slot() {
    let m = files(&[("chapters/c1.toml", "[[step]]\nid = \"a\"\ntitle = \"a.t\"\ntext = \"a.x\"\nslot = { part = \"3020\", at = [10.0, 0.0, -20.0] }\n")]);
    let pack = load(&m).unwrap();
    let slot = pack.chapters[0].steps[0].slots.first().expect("slot parsed");
    assert_eq!((slot.part.as_str(), slot.at), ("3020", [10.0, 0.0, -20.0]));
}

#[test]
fn a_step_can_carry_several_slots() {
    let m = files(&[("chapters/c1.toml", "[[step]]\nid = \"a\"\ntitle = \"a.t\"\ntext = \"a.x\"\nslot = [{ part = \"3701\", at = [0.0, 0.0, -10.0] }, { part = \"3701\", at = [0.0, 0.0, 10.0] }]\n")]);
    assert_eq!(load(&m).unwrap().chapters[0].steps[0].slots.len(), 2);
}
