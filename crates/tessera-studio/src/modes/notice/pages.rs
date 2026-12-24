//! The pages themselves: drawing them again, the views of the steps, the export.

use super::*;

impl NoticeMode {
    /// The words of the cover and chapter pages, in the language of the studio.
    pub(super) fn cover_text(&self, lang: usize) -> CoverText {
        let t = |key: &str| tr_in(lang, key, &[]);
        let ta = tr_in;
        // "42110_-_land_rover_defender.mpd": the number is the title, the rest the subtitle
        let stem = self.save_path.file_name().and_then(|n| n.to_str()).map(|n| n.trim_end_matches(".notice.json").to_string()).unwrap_or_default();
        let spaced = stem.replace('_', " ");
        let (title, subtitle) = match spaced.split_once(" - ") {
            Some((a, b)) => (a.trim().to_string(), title_case(b.trim())),
            None => (spaced.trim().to_string(), String::new()),
        };
        let texts = PageTexts {
            manual: t("notice.p_manual"),
            steps: t("notice.p_steps"),
            chapters: t("notice.p_chapters"),
            parts: t("notice.p_parts"),
            chapter_range: t("notice.p_range"),
            replaces: t("notice.p_replaces"),
            replaces_count: t("notice.p_replaces_count"),
            chapter_builds: t("notice.p_builds"),
            chapter_first: t("notice.p_first"),
            sub_done: t("notice.p_sub_done"),
            mount: t("notice.p_mount"),
            library: self.release.as_deref().map(|r| ta(lang, "notice.p_library", &[r])),
            lego: t("notice.p_lego"),
            generated: ta(lang, "notice.p_generated", &[env!("CARGO_PKG_VERSION"), &today()]),
            contents: t("notice.p_contents"),
            cover_page: t("notice.p_cover"),
            parts_list: t("notice.p_parts_list"),
            credits: t("notice.p_credits"),
            steps_range: t("notice.p_steps_range"),
            credit_model: t("notice.p_credit_model"),
            credit_notice: t("notice.p_credit_notice"),
            credit_parts: t("notice.p_credit_parts"),
            credit_parts_intro: t("notice.p_credit_parts_intro"),
            credit_title: t("notice.p_credit_title"),
            credit_author: t("notice.p_credit_author"),
            credit_license: t("notice.p_credit_license"),
            credit_editor: t("notice.p_credit_editor"),
            credit_layout: t("notice.p_credit_layout"),
        };
        CoverText { title, subtitle, texts }
    }

    /// Starts drawing the pages again (a change in the notice or the model). The pages shown stay
    /// until the new ones replace them one by one; a build already running is dropped.
    pub(super) fn rebuild(&mut self, win: &mut Win) {
        self.notice.prune(self.infos.len() as u32);
        self.dirty_since = None;
        let (chapters, map) = plan(&self.loaded.model, &self.notice);
        self.chapters = chapters;
        self.map = map;
        // the first time, every chapter is folded but the one the reader is in
        if !self.folded_at_start && !self.chapters.is_empty() {
            self.folded_at_start = true;
            let here = self.chapters.iter().position(|c| c.first_step <= self.step && self.step <= c.last_step);
            self.collapsed = (0..self.chapters.len()).filter(|&i| Some(i) != here).collect();
        }
        self.collapsed.retain(|&i| i < self.chapters.len());
        // The notice is kept next to the model on the desktop; the browser has no file system.
        #[cfg(not(target_arch = "wasm32"))]
        if let Err(e) = crate::platform::write_file(&self.save_path, self.notice.to_json()) {
            self.status = e.to_string();
        }
        // pages drawn for another language are of the notice as it was
        self.other = None;
        self.sharp = None;
        self.big = None;
        self.big_next = None;
        match self.new_build(win, notice_lang()) {
            Ok(build) => {
                let n = build.page_count();
                if n != self.pages.len() {
                    // A different number of pages (steps per page, orientation): nothing shown fits.
                    self.pages = (0..n).map(|_| None).collect();
                    self.thumbs = (0..n).map(|_| None).collect();
                    self.big = None;
                }
                self.page_count = n;
                self.selected.retain(|&p| p < n);
                self.scale = build.scale();
                self.progress = (0, n);
                self.build = Some(build);
                self.running = true;
            }
            Err(e) => {
                self.build = None;
                self.running = false;
                self.status = e;
            }
        }
    }

    /// What the credits page says of the model (from its header: title, author, licence) and of the notice.
    fn credit_lines(&self, lang: usize, editor: &str) -> (Vec<(String, String)>, Vec<(String, String)>) {
        let text = std::fs::read_to_string(&self.model_path).ok();
        let h = text.map(|t| tessera_core::Document::from_text(&t).header(0)).unwrap_or_default();
        let t = |key: &str| tr_in(lang, key, &[]);
        let title = Some(self.cover_text(lang).title).filter(|n| !n.is_empty()).unwrap_or(h.description);
        let model = vec![(t("notice.p_credit_title"), title), (t("notice.p_credit_author"), h.author), (t("notice.p_credit_license"), h.license)];
        let notice = vec![(t("notice.p_credit_editor"), editor.to_string()), (t("notice.p_credit_layout"), format!("Tessera {}", env!("CARGO_PKG_VERSION")))];
        (model, notice)
    }

    /// A build of the notice's pages with their words in `lang`.
    fn new_build(&mut self, win: &mut Win, lang: usize) -> Result<NoticeBuild, String> {
        self.new_build_with(win, lang, Some(PAGES_MEMORY), false)
    }

    /// [`NoticeMode::new_build`] with its own memory ceiling and whether it draws only the pages asked for.
    fn new_build_with(&mut self, win: &mut Win, lang: usize, max_bytes: Option<usize>, on_demand: bool) -> Result<NoticeBuild, String> {
        let credits = Some(self.credit_lines(lang, &win.ui.state.timeline.s.tl.editor));
        let custom_pictures = self.custom_pictures(win);
        let options = BuildOptions { max_bytes, on_demand, banner: Some(banner()), cover: Some(self.cover_text(lang)), substitutes: self.loaded.substitutes.clone(), credits, lang: LANGUAGES[lang].0.to_string(), custom_pictures, ..Default::default() };
        NoticeBuild::new(&mut win.renderer, &mut self.loaded.builder, &self.loaded.colors, &self.loaded.model, &self.notice, &options)
    }

    /// Draws, a little at a time, the pages of the export's next language when it is not the application's
    /// (whose pages are the ones on screen), and writes them once they are there.
    pub(super) fn advance_export(&mut self, win: &mut Win) {
        if self.stream.is_some() || self.start_stream {
            self.advance_stream(win);
            return;
        }
        // a change still to be drawn: the pages would not be the notice's
        if self.dirty_since.is_some() {
            return;
        }
        let Some(job) = &self.export_pending else {
            self.other = None;
            return;
        };
        let Some(&lang) = job.langs.first() else { return };
        if lang == notice_lang() {
            self.run_pending_export();
            return;
        }
        // a PDF in another language is drawn page by page, at full size, rather than kept whole
        if job.pdf {
            self.start_stream = true;
            return;
        }
        let wanted = job.pages.clone();
        if self.other.as_ref().is_none_or(|o| o.lang != lang) {
            match self.new_build(win, lang) {
                Ok(build) => self.other = Some(OtherPages { lang, pages: (0..build.page_count()).map(|_| None).collect(), build }),
                Err(e) => {
                    self.export_pending = None;
                    self.status = e;
                    return;
                }
            }
        }
        let Some(other) = &mut self.other else { return };
        other.build.want(&wanted);
        let result = other.build.poll(&mut win.renderer, &mut self.loaded.builder, Duration::from_millis(10));
        for (i, canvas) in other.build.take_ready() {
            if let Some(slot) = other.pages.get_mut(i) {
                *slot = Some(canvas);
            }
        }
        if let Err(e) = result {
            self.other = None;
            self.export_pending = None;
            self.status = e;
            return;
        }
        self.status = ta("notice.export_drawing", &[LANGUAGES[lang].1]);
        if wanted.iter().all(|&i| other.pages.get(i).is_some_and(Option::is_some)) {
            let Some(other) = self.other.take() else { return };
            let canvases: Vec<Canvas> = other.pages.into_iter().enumerate().filter(|(i, _)| wanted.contains(i)).filter_map(|(_, c)| c).collect();
            if let Some(job) = self.export_pending.take() {
                let written = self.write_export(&job, lang, &canvases);
                self.export_written(job, written);
            }
        }
    }

    /// The pages to have at full size: the one on screen, and the next when the view shows two.
    fn sharp_pages(&self) -> Vec<usize> {
        let current = self.current_page();
        let mut pages = vec![current];
        if self.two_pages && current + 1 < self.page_count {
            pages.push(current + 1);
        }
        pages
    }

    /// Whether the pages on screen are still to be drawn at full size.
    pub(super) fn sharp_busy(&self) -> bool {
        self.scale < 0.99 && self.dirty_since.is_none() && !self.sharp.as_ref().is_some_and(|s| s.failed || self.sharp_pages().iter().all(|&p| s.canvas(p).is_some()))
    }

    /// Draws the pages on screen at full size with a build of its own that draws only them, when the pages kept are
    /// smaller than asked: what is read is sharp, the strip's thumbnails stay light.
    pub(super) fn advance_sharp(&mut self, win: &mut Win) {
        if !self.sharp_busy() || self.stream.is_some() {
            return;
        }
        if self.sharp.is_none() {
            match self.new_build_with(win, notice_lang(), None, true) {
                Ok(build) => self.sharp = Some(Sharp { build, wanted: vec![], done: vec![], failed: false }),
                Err(_) => return,
            }
        }
        let wanted = self.sharp_pages();
        let Some(sharp) = &mut self.sharp else { return };
        sharp.done.retain(|(p, _)| wanted.contains(p));
        sharp.wanted = wanted.clone();
        sharp.build.want(&wanted);
        match sharp.build.poll(&mut win.renderer, &mut self.loaded.builder, Duration::from_millis(10)) {
            Ok(_) => {
                for (i, canvas) in sharp.build.take_ready() {
                    if wanted.contains(&i) {
                        sharp.done.push((i, canvas));
                    }
                }
            }
            Err(_) => sharp.failed = true,
        }
    }

    /// Makes the texture of the next page at the size of the view, for the two-page view (the thumbnail would be blurred).
    pub(super) fn ensure_big_next(&mut self, ctx: &egui::Context) {
        let next = self.current_page() + 1;
        if !self.two_pages || next >= self.page_count {
            self.big_next = None;
            return;
        }
        let sharp = self.sharp.as_ref().and_then(|s| s.canvas(next));
        if self.big_next.as_ref().is_some_and(|(p, _, was)| *p == next && (*was || sharp.is_none())) {
            return;
        }
        let was = sharp.is_some();
        self.big_next = sharp.or_else(|| self.pages.get(next).and_then(|c| c.as_ref())).map(|c| {
            let img = egui::ColorImage::from_rgba_unmultiplied([c.w as usize, c.h as usize], &c.px);
            (next, ctx.load_texture("page_next", img, egui::TextureOptions::LINEAR), was)
        });
    }

    /// Starts, then goes on with, a PDF written page by page: the build draws a few pages ahead at full size, each goes into
    /// the file as soon as it is the next, and is let go.
    fn advance_stream(&mut self, win: &mut Win) {
        if self.dirty_since.is_some() {
            return;
        }
        if self.start_stream {
            self.start_stream = false;
            let Some(job) = self.export_pending.take() else { return };
            let Some(&lang) = job.langs.first() else { return };
            let stem = self.export_stem();
            let (first, last, whole) = (job.pages[0], job.pages[job.pages.len() - 1], job.pages.len() == self.pages.len());
            let tag = job.tagged.then(|| LANGUAGES[lang].0);
            let name = export_name(&stem, tag, true, first, last, whole);
            #[cfg(not(target_arch = "wasm32"))]
            let file = {
                let dir = self.model_path.parent().map(std::path::Path::to_path_buf).unwrap_or_default();
                match rfd::FileDialog::new().set_title(t("notice.export_save_title")).add_filter("PDF", &["pdf"]).set_directory(&dir).set_file_name(&name).save_file() {
                    Some(f) => f.display().to_string(),
                    None => {
                        self.status = t("notice.export_cancelled");
                        return;
                    }
                }
            };
            #[cfg(target_arch = "wasm32")]
            let file = name;
            match self.new_build_with(win, lang, None, true) {
                Ok(build) => self.stream = Some(PdfStream { job, lang, build, pdf: tessera_render::PdfWriter::new(150.0), file, next: 0, held: Default::default() }),
                Err(e) => self.status = e,
            }
            return;
        }
        let Some(mut stream) = self.stream.take() else { return };
        let total = stream.job.pages.len();
        // a few pages ahead: enough to keep the GPU busy, few enough to hold little
        let ahead: Vec<usize> = stream.job.pages.iter().copied().skip(stream.next).take(3).collect();
        stream.build.want(&ahead);
        let result = stream.build.poll(&mut win.renderer, &mut self.loaded.builder, Duration::from_millis(10));
        for (i, canvas) in stream.build.take_ready() {
            if stream.job.pages.contains(&i) {
                stream.held.insert(i, canvas);
            }
        }
        if let Err(e) = result {
            self.status = e;
            return;
        }
        while let Some(&page) = stream.job.pages.get(stream.next) {
            let Some(canvas) = stream.held.remove(&page) else { break };
            if let Err(e) = self.pdf_page(&mut stream.pdf, &stream.job.pages, stream.next, &canvas) {
                self.status = e;
                return;
            }
            stream.next += 1;
        }
        self.status = ta("notice.export_page", &[&stream.next.to_string(), &total.to_string(), LANGUAGES[stream.lang].1]);
        if stream.next < total {
            self.stream = Some(stream);
            return;
        }
        let PdfStream { job, pdf, file, .. } = stream;
        let written = crate::platform::save_bytes(&file, &pdf.finish()).map(|_| file);
        self.export_written(job, written);
    }

    /// The pages to draw first: the one on screen, then the ones the lists show, nearest first.
    pub(super) fn wanted(&self) -> Vec<usize> {
        let current = self.current_page();
        let mut around: Vec<usize> = self.seen.iter().copied().filter(|&p| p != current && p < self.page_count).collect();
        around.sort_by_key(|&p| p.abs_diff(current));
        around.dedup();
        around.truncate(LOOK_AHEAD);
        let mut wanted = vec![current];
        if let Some(job) = &self.export_pending {
            wanted.extend(job.pages.iter().copied().filter(|&p| p != current).take(LOOK_AHEAD));
        }
        wanted.extend(around);
        wanted
    }

    /// Moves the running build on and takes the pages it finished. It never waits for the GPU and
    /// stops after a few milliseconds, so the window and the browser page stay alive.
    pub(super) fn advance(&mut self, win: &mut Win) {
        if !self.running {
            return;
        }
        let wanted = self.wanted();
        let Some(build) = &mut self.build else { return };
        build.want(&wanted);
        let result = build.poll(&mut win.renderer, &mut self.loaded.builder, Duration::from_millis(10));
        let ready = build.take_ready();
        self.rects.extend(build.picture_rects().iter().map(|(k, v)| (*k, *v)));
        let done = matches!(result, Ok(Progress::Done));
        match result {
            Ok(Progress::Working { done, total }) => self.progress = (done, total),
            Ok(Progress::Done) => self.progress = (self.page_count, self.page_count),
            Err(e) => {
                self.build = None;
                self.running = false;
                self.status = e;
            }
        }
        for (i, canvas) in ready {
            self.store(&win.ui.ctx, i, canvas);
        }
        if done {
            self.running = false;
            self.status = String::new();
        }
        self.run_pending_export();
    }

    /// Writes the waiting export's next language, when it is the application's and every page it needs has
    /// been drawn. The other languages are drawn apart (see [`NoticeMode::advance_export`]).
    pub(super) fn run_pending_export(&mut self) {
        let ready = self.export_pending.as_ref().is_some_and(|j| j.langs.first() == Some(&notice_lang()) && j.pages.iter().all(|&i| self.pages.get(i).is_some_and(Option::is_some)));
        if ready {
            if let Some(job) = self.export_pending.take() {
                self.export(job);
            }
        }
    }

    /// Keeps a finished page, and makes its small texture (and the full-size one if it is on screen).
    pub(super) fn store(&mut self, ctx: &egui::Context, i: usize, canvas: Canvas) {
        if i >= self.pages.len() {
            return;
        }
        self.thumbs[i] = Some(ctx.load_texture(format!("thumb{i}"), small(&canvas, THUMB_HEIGHT), egui::TextureOptions::LINEAR));
        if self.big.as_ref().is_some_and(|(p, _)| *p == i) {
            self.big = None;
        }
        // the page of a step the user turned is drawn again: the preview has done its job
        if self.turning.as_ref().is_some_and(|t| t.committed && self.page_of_subject(t.subject) == Some(i)) {
            self.turning = None;
        }
        self.pages[i] = Some(canvas);
    }

    /// Makes the full-size texture of the page on screen when it has none (only that page has one).
    pub(super) fn ensure_big(&mut self, ctx: &egui::Context) {
        let current = self.current_page();
        let sharp = self.sharp.as_ref().and_then(|s| s.canvas(current));
        // the sharp page replaces the small one the moment it is there
        if self.big.as_ref().is_some_and(|(p, _)| *p == current) && (sharp.is_none() || self.big_sharp) {
            return;
        }
        self.big_sharp = sharp.is_some();
        self.big = sharp.or_else(|| self.pages.get(current).and_then(|c| c.as_ref())).map(|c| {
            let img = egui::ColorImage::from_rgba_unmultiplied([c.w as usize, c.h as usize], &c.px);
            (current, ctx.load_texture("page_big", img, egui::TextureOptions::LINEAR))
        });
    }

    /// What the page on screen shows in 3D, if it can be turned (not the parts list).
    pub(super) fn subject(&self) -> Option<Subject> {
        match self.map.pages.get(self.current_page())? {
            PageKind::Steps(_) => Some(Subject::Step(self.step)),
            PageKind::Attach { chapter, .. } if self.mount_held == Some(*chapter) => Some(Subject::Mount(*chapter)),
            PageKind::Attach { .. } => Some(Subject::Step(self.step)),
            PageKind::Cover => Some(Subject::Cover),
            PageKind::ChapterOpener { chapter, .. } => Some(Subject::Chapter(*chapter)),
            PageKind::PartsList(_) | PageKind::Contents | PageKind::Credits | PageKind::Custom(_) => None,
        }
    }

    /// The page a subject is drawn on.
    pub(super) fn page_of_subject(&self, subject: Subject) -> Option<usize> {
        match subject {
            Subject::Step(s) => self.map.page_of_step(s),
            Subject::Mount(c) => self.map.pages.iter().position(|k| matches!(k, PageKind::Attach { chapter, .. } if *chapter == c)),
            Subject::Cover => self.map.pages.iter().position(|k| matches!(k, PageKind::Cover)),
            Subject::Chapter(c) => self.map.pages.iter().position(|k| matches!(k, PageKind::ChapterOpener { chapter, .. } if *chapter == c)),
        }
    }

    /// The orientation the author gave a subject, if any.
    pub(super) fn given_orientation(&self, subject: Subject) -> Option<Orientation> {
        match subject {
            Subject::Step(s) => self.notice.spec(s).orientation,
            Subject::Mount(c) => self.chapters.get(c).and_then(|c| self.notice.mount_orientations.get(&c.last_step).copied()),
            Subject::Cover => self.notice.cover_orientation,
            Subject::Chapter(c) => self.chapters.get(c).and_then(|c| self.notice.chapter_orientations.get(&c.first_step).copied()),
        }
    }

    pub(super) fn orientation_of_subject(&self, subject: Subject) -> Orientation {
        // on the model, until it is turned for itself, the sub-assembly is seen as the chapter's last step is
        if let Subject::Mount(c) = subject {
            let step = self.chapters.get(c).map(|c| c.last_step).and_then(|s| self.notice.spec(s).orientation);
            return self.given_orientation(subject).or(step).unwrap_or(Orientation::DEFAULT);
        }
        self.given_orientation(subject).unwrap_or(Orientation::DEFAULT)
    }

    pub(super) fn set_orientation(&mut self, subject: Subject, o: Option<Orientation>) {
        match subject {
            Subject::Step(s) => self.notice.spec_mut(s).orientation = o,
            Subject::Mount(c) => {
                if let Some(last) = self.chapters.get(c).map(|c| c.last_step) {
                    match o {
                        Some(o) => self.notice.mount_orientations.insert(last, o),
                        None => self.notice.mount_orientations.remove(&last),
                    };
                }
            }
            Subject::Cover => self.notice.cover_orientation = o,
            Subject::Chapter(c) => {
                if let Some(first) = self.chapters.get(c).map(|c| c.first_step) {
                    match o {
                        Some(o) => {
                            self.notice.chapter_orientations.insert(first, o);
                        }
                        None => {
                            self.notice.chapter_orientations.remove(&first);
                        }
                    }
                }
            }
        }
    }

    /// Gives the orientation on screen (as the user has turned it) to the steps of `scope`, or takes it back
    /// from them (`reset`): they are drawn from the default view again. The cover and the chapter openings
    /// have no scope: only the page itself.
    pub(super) fn apply_orientation(&mut self, scope: Scope, reset: bool) {
        let Some(subject) = self.subject() else { return };
        let o = (!reset).then(|| self.turning.as_ref().filter(|t| t.subject == subject).map(|t| t.orientation).unwrap_or_else(|| self.orientation_of_subject(subject)));
        let Subject::Step(step) = subject else {
            self.set_orientation(subject, o);
            if reset {
                self.turning = None;
            } else if let Some(t) = self.turning.as_mut().filter(|t| t.subject == subject) {
                t.committed = true;
            }
            return;
        };
        let chapter = self.chapters.iter().find(|c| c.first_step <= step && step <= c.last_step).map(|c| (c.first_step, c.last_step));
        let range = scope_steps(scope, step, chapter, self.infos.len() as u32);
        for s in range.clone() {
            self.notice.spec_mut(s).orientation = o;
        }
        // "the following ones" copy the step's look, which the step itself then keeps
        if scope == Scope::Following && !reset {
            self.notice.spec_mut(step).orientation = o;
        }
        if range.contains(&step) {
            if reset {
                self.turning = None;
            } else if let Some(t) = self.turning.as_mut().filter(|t| t.subject == subject) {
                t.committed = true;
            }
        }
    }

    /// Keeps the picture drawn while the user turns a view up to date: collects the one that came back, and
    /// starts another from the latest orientation when there is none on its way.
    pub(super) fn advance_turning(&mut self, win: &mut Win) {
        let Some(t) = &mut self.turning else { return };
        if let Some(result) = t.job.as_ref().and_then(|j| j.poll(win.renderer.device())) {
            t.job = None;
            match result {
                Ok(p) => t.texture = Some(win.ui.ctx.load_texture("turn_preview", egui::ColorImage::from_rgba_unmultiplied([p.w as usize, p.h as usize], &p.px), egui::TextureOptions::LINEAR)),
                Err(e) => self.status = e,
            }
        }
        if t.job.is_none() && t.stale {
            t.stale = false;
            if let Some(build) = &self.build {
                let made = match t.subject {
                    Subject::Step(step) => build.preview_step(&mut win.renderer, &mut self.loaded.builder, step, t.orientation),
                    Subject::Mount(c) => build.preview_mount(&mut win.renderer, &mut self.loaded.builder, c, t.orientation),
                    other => match self.map.pages.iter().position(|k| match (other, k) { (Subject::Cover, PageKind::Cover) => true, (Subject::Chapter(c), PageKind::ChapterOpener { chapter, .. }) => c == *chapter, _ => false }) {
                        Some(p) => build.preview_page(&mut win.renderer, &mut self.loaded.builder, p, t.orientation),
                        None => Err("no such page".into()),
                    },
                };
                match made {
                    Ok(job) => t.job = Some(job),
                    Err(e) => self.status = e,
                }
            }
        }
    }

    /// Starts or goes on with an export. What can be written at once is: the application's language, once its
    /// pages are drawn. The rest waits in `export_pending`.
    pub(super) fn export(&mut self, job: ExportJob) {
        let Some(&lang) = job.langs.first() else { return };
        if job.pages.is_empty() {
            return;
        }
        // A PDF whose pages on screen were drawn smaller than asked (the memory ceiling) or are of another language is
        // drawn again, page by page, at full size.
        if job.pdf && (lang != notice_lang() || self.scale < 0.99) && self.stream.is_none() {
            self.export_pending = Some(job);
            self.start_stream = true;
            return;
        }
        if lang != notice_lang() || job.pages.iter().any(|&i| !self.pages.get(i).is_some_and(Option::is_some)) {
            // some of its pages are still to be drawn: it goes on when they are there
            self.status = t("notice.export_waiting");
            self.export_pending = Some(job);
            return;
        }
        // The pages move out of their slots for the encoder, and back: nothing is copied.
        let all: Vec<Canvas> = job.pages.iter().filter_map(|&i| self.pages[i].take()).collect();
        let written = self.write_export(&job, lang, &all);
        for (&i, c) in job.pages.iter().zip(all) {
            self.pages[i] = Some(c);
        }
        self.export_written(job, written);
    }

    /// The PDF of `pages` (indices of the plan), drawn as `canvases`: links, outline and searchable text included.
    pub(super) fn build_pdf(&self, pages: &[usize], canvases: &[Canvas]) -> Result<Vec<u8>, String> {
        let mut pdf = tessera_render::PdfWriter::new(150.0 * self.scale);
        for (n, c) in canvases.iter().enumerate() {
            self.pdf_page(&mut pdf, pages, n, c)?;
        }
        Ok(pdf.finish())
    }

    /// Adds page `n` of a file made of `pages` (indices of the plan) to `pdf`: its links, and its entry in the outline (the
    /// cover, each chapter's opener, the parts list).
    fn pdf_page(&self, pdf: &mut tessera_render::PdfWriter, pages: &[usize], n: usize, c: &Canvas) -> Result<(), String> {
        // where each page of the plan is in this file: what the links lead to
        let place: std::collections::HashMap<usize, usize> = pages.iter().enumerate().map(|(n, &i)| (i, n)).collect();
        pdf.add_page_linked(c, &|page| place.get(&page).copied())?;
            // the outline: the cover, each chapter's opener, the parts list
            let title = match self.map.pages.get(pages[n]) {
                Some(PageKind::Cover) => Some(t("notice.cover")),
                Some(PageKind::ChapterOpener { chapter, .. }) => self.chapters.get(*chapter).map(|c| format!("{} · {}", chapter + 1, self.notice.chapter_titles.get(&c.first_step).cloned().unwrap_or_else(|| c.name.clone()))),
                Some(PageKind::PartsList(0)) => Some(t("notice.parts_list")),
                Some(PageKind::Contents) => Some(t("notice.contents_page")),
                Some(PageKind::Credits) => Some(t("notice.credits_page")),
                Some(PageKind::Custom(i)) => self.notice.custom.get(*i).filter(|p| p.in_contents).map(|p| p.name.clone()),
                _ => None,
            };
            if let Some(title) = title {
                pdf.add_bookmark(&title, n);
            }
        Ok(())
    }

    /// Writes the PDF or the PNG pages of one language: into `tessera-shots/` on the desktop, as downloads in
    /// the browser. Gives what was written.
    fn write_export(&self, job: &ExportJob, lang: usize, canvases: &[Canvas]) -> Result<String, String> {
        let stem = self.export_stem();
        #[cfg(not(target_arch = "wasm32"))]
        let dir = self.model_path.parent().map(std::path::Path::to_path_buf).unwrap_or_default();
        let (pages, tag) = (&job.pages, job.tagged.then(|| LANGUAGES[lang].0));
        let (first, last, whole) = (pages[0], pages[pages.len() - 1], pages.len() == self.pages.len());
        if job.pdf {
            // pages drawn smaller to fit the memory are still an A4 on paper, at a lower resolution
            let name = export_name(&stem, tag, true, first, last, whole);
            // on the desktop the user chooses where it goes (the dialog asks before replacing a file)
            #[cfg(not(target_arch = "wasm32"))]
            let file = match rfd::FileDialog::new().set_title(t("notice.export_save_title")).add_filter("PDF", &["pdf"]).set_directory(&dir).set_file_name(&name).save_file() {
                Some(f) => f.display().to_string(),
                None => return Err(t("notice.export_cancelled")),
            };
            #[cfg(target_arch = "wasm32")]
            let file = name;
            let pdf = self.build_pdf(pages, canvases)?;
            crate::platform::save_bytes(&file, &pdf).map(|_| file)
        } else {
            #[cfg(not(target_arch = "wasm32"))]
            let folder = match rfd::FileDialog::new().set_title(t("notice.export_folder_title")).set_directory(&dir).pick_folder() {
                Some(f) => f,
                None => return Err(t("notice.export_cancelled")),
            };
            #[cfg(target_arch = "wasm32")]
            let folder = std::path::PathBuf::new();
            let place = |i: usize| folder.join(export_name(&stem, tag, false, i, i, false)).display().to_string();
            // nothing is replaced without asking
            #[cfg(not(target_arch = "wasm32"))]
            {
                let existing = pages.iter().filter(|&&i| std::path::Path::new(&place(i)).exists()).count();
                if existing > 0 {
                    let answer = rfd::MessageDialog::new().set_title(t("notice.export_replace_title")).set_description(ta("notice.export_replace", &[&existing.to_string(), &folder.display().to_string()])).set_buttons(rfd::MessageButtons::YesNo).show();
                    if answer != rfd::MessageDialogResult::Yes {
                        return Err(t("notice.export_cancelled"));
                    }
                }
            }
            for (&i, c) in pages.iter().zip(canvases) {
                crate::platform::save_bytes(&place(i), &encode_png(c)?)?;
            }
            let shown = place(first);
            Ok(if pages.len() == 1 { shown } else { shown.replace(&format!("{:02}.png", first + 1), "NN.png") })
        }
    }

    /// Notes a language written, and keeps the export for the ones left.
    fn export_written(&mut self, mut job: ExportJob, written: Result<String, String>) {
        match written {
            Ok(file) => {
                job.written.push(file);
                job.langs.remove(0);
                self.status = ta("notice.exported", &[&job.written.join(", ")]);
                if !job.langs.is_empty() {
                    self.export_pending = Some(job);
                }
            }
            Err(e) => self.status = e,
        }
    }
}
