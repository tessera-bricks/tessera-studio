//! What the modes share: the document as the editor last left it. The editor bumps the revision
//! each time the model changes; the viewer and the instructions notice it when they are shown and
//! rebuild from the new text, so no mode shows a stale model. (The 3D scenes are still one per
//! mode: a single shared scene is the next step, see the architecture notes.)

use std::cell::RefCell;
use crate::library::Library;
use std::rc::Rc;

#[derive(Default)]
pub struct Project {
    /// Grows each time the editor changes the model.
    pub revision: u64,
    /// The model text as of `revision` (`None` until the editor has changed something).
    pub text: Option<String>,
    /// The LDraw library, to rebuild a model from `text`.
    pub lib: Library,
}

pub type SharedProject = Rc<RefCell<Project>>;

impl Project {
    pub fn shared(lib: Library) -> SharedProject {
        Rc::new(RefCell::new(Project { lib, ..Default::default() }))
    }

    /// The text to rebuild from if the project moved past `seen`, with its revision.
    pub fn newer_than(&self, seen: u64) -> Option<(u64, &str)> {
        (self.revision != seen).then_some(()).and(self.text.as_deref()).map(|t| (self.revision, t))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mode_sees_a_change_once() {
        let p = Project::shared(Library::default());
        assert_eq!(p.borrow().newer_than(0), None);
        {
            let mut b = p.borrow_mut();
            b.revision = 3;
            b.text = Some("0 hello".into());
        }
        assert_eq!(p.borrow().newer_than(0), Some((3, "0 hello")));
        assert_eq!(p.borrow().newer_than(3), None);
    }
}
