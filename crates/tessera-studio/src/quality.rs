//! The quality check as a report: the same text for the panel's Export button and for `tessera-studio check`.

use crate::i18n::{t, ta};
use tessera_core::{Issue, Severity};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Json,
    Csv,
    Text,
    /// One page to read, with a picture of each problem (needs the model: see [`render_html`]).
    Html,
}

impl Format {
    pub fn parse(name: &str) -> Option<Format> {
        match name.to_lowercase().as_str() {
            "json" => Some(Format::Json),
            "csv" => Some(Format::Csv),
            "text" | "txt" | "md" => Some(Format::Text),
            "html" | "htm" => Some(Format::Html),
            _ => None,
        }
    }

    /// The format a file name asks for (`.json`, `.csv`; anything else is text).
    pub fn from_path(path: &str) -> Format {
        path.rsplit_once('.').and_then(|(_, ext)| Format::parse(ext)).unwrap_or(Format::Text)
    }
}

fn severity_key(s: Severity) -> &'static str {
    match s {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Info => "info",
    }
}

/// How many errors, warnings and infos.
pub fn counts(issues: &[Issue]) -> (usize, usize, usize) {
    let n = |s: Severity| issues.iter().filter(|i| i.severity == s).count();
    (n(Severity::Error), n(Severity::Warning), n(Severity::Info))
}

fn file_name(files: &[String], i: usize) -> String {
    match files.get(i) {
        Some(n) if !n.is_empty() => n.clone(),
        _ => t("me.main_model"),
    }
}

/// The problems by file, files in document order, only those with a problem; the main model first.
fn by_file(issues: &[Issue]) -> Vec<(usize, Vec<&Issue>)> {
    let mut out: Vec<(usize, Vec<&Issue>)> = Vec::new();
    let mut order: Vec<usize> = issues.iter().map(|i| i.file).collect();
    order.sort_unstable();
    order.dedup();
    for f in order {
        out.push((f, issues.iter().filter(|i| i.file == f).collect()));
    }
    out
}

fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// The report of `issues` (found in `model`, whose files are named in `files`).
pub fn render(model: &str, issues: &[Issue], files: &[String], format: Format) -> String {
    let (errors, warnings, infos) = counts(issues);
    let title = |i: &Issue| t(&format!("dbg.{}", i.code));
    match format {
        Format::Json => {
            let row = |i: &Issue| {
                serde_json::json!({
                    "severity": severity_key(i.severity),
                    "code": i.code,
                    "title": title(i),
                    "file": file_name(files, i.file),
                    "line": i.line,
                    "subject": i.subject,
                    "fixable": i.fix.is_some(),
                    "score_ldu": i.score,
                    "category": i.category(),
                })
            };
            let rows: Vec<serde_json::Value> = issues.iter().map(row).collect();
            let groups: Vec<serde_json::Value> = by_file(issues)
                .into_iter()
                .map(|(f, list)| {
                    let own: Vec<Issue> = list.iter().map(|i| (*i).clone()).collect();
                    let (e, w, n) = counts(&own);
                    serde_json::json!({ "group": file_name(files, f), "errors": e, "warnings": w, "infos": n, "issues": list.iter().map(|i| row(i)).collect::<Vec<_>>() })
                })
                .collect();
            let doc = serde_json::json!({ "model": model, "summary": { "errors": errors, "warnings": warnings, "infos": infos }, "groups": groups, "issues": rows });
            serde_json::to_string_pretty(&doc).unwrap_or_default() + "\n"
        }
        Format::Csv => {
            let mut out = String::from("severity,code,title,file,line,subject,fixable,score_ldu,category\n");
            for i in by_file(issues).into_iter().flat_map(|(_, l)| l) {
                let line = i.line.map_or(String::new(), |l| l.to_string());
                out.push_str(&format!("{},{},{},{},{},{},{},{},{}\n", severity_key(i.severity), i.code, csv_field(&title(i)), csv_field(&file_name(files, i.file)), line, csv_field(&i.subject), u8::from(i.fix.is_some()), i.score.map_or(String::new(), |s| format!("{s:.3}")), i.category().unwrap_or("")));
            }
            out
        }
        Format::Html => render_html(model, issues, files, &[], &[]),
        Format::Text => {
            let mut out = format!("{} — {model}\n", t("dbg.title"));
            for (f, list) in by_file(issues) {
                let own: Vec<Issue> = list.iter().map(|i| (*i).clone()).collect();
                let (e, w, n) = counts(&own);
                out.push_str(&format!("\n== {}  ({e} / {w} / {n})\n", file_name(files, f)));
                for i in list {
                    let tag = match i.severity {
                        Severity::Error => "ERR ",
                        Severity::Warning => "WARN",
                        Severity::Info => "info",
                    };
                    let place = i.line.map_or(String::new(), |l| format!("  ({})", ta("dbg.line", &[&l.to_string()])));
                    let subject = if i.subject.is_empty() { String::new() } else { format!("  {}", i.subject) };
                    let fix = if i.fix.is_some() { " [fix]" } else { "" };
                    let gap = i.category().map_or(String::new(), |c| format!("  Δ{:.2} LDU {}", i.score.unwrap_or(0.0), t(&format!("dbg.gap_{c}"))));
                    out.push_str(&format!("{tag} {}{subject}{gap}{place}{fix}\n", title(i)));
                }
            }
            out.push('\n');
            if issues.is_empty() {
                out.push_str(&t("dbg.clean"));
                out.push('\n');
            }
            out.push_str(&format!("{errors} / {warnings} / {infos}  ({})\n", t("dbg.summary_keys")));
            out
        }
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

const REPORT_CSS: &str = "body{margin:0;background:#14161a;color:#d8dce3;font:14px Inter,Helvetica,Arial,sans-serif}\
header{padding:28px 40px 8px;display:flex;justify-content:space-between;align-items:flex-start}h1{margin:0 0 6px;font-size:26px;color:#fff}.sub{color:#8a919e;font-size:13px}\
.tot{display:flex;gap:12px;padding:12px 40px}.tot div{background:#1d2026;border-radius:8px;padding:10px 16px;min-width:110px}.tot b{display:block;font-size:22px;margin-top:4px}\
.bar{display:flex;gap:8px;align-items:center;padding:8px 40px 16px;flex-wrap:wrap}.bar span{color:#8a919e;font-size:12px}\
button,input{font:inherit;font-size:12px;border:0;border-radius:13px;padding:6px 12px;background:#23272e;color:#b4bac6;cursor:pointer}button.on{background:#2f6fed;color:#fff}input{width:260px;cursor:text;background:#1d2026;border:1px solid #2c313a}\
main{display:flex;gap:24px;padding:0 40px 40px}nav{width:240px;flex:none;position:sticky;top:12px;align-self:flex-start;max-height:90vh;overflow:auto}nav a{display:flex;justify-content:space-between;padding:7px 10px;border-radius:6px;color:#b4bac6;text-decoration:none;font-size:12px}nav a:hover{background:#23272e}\
section{flex:1;min-width:0}.gh{background:#1d2026;border-radius:8px;padding:12px 18px;margin:0 0 12px;display:flex;justify-content:space-between}.gh h2{margin:0;font-size:16px;color:#fff}.gh small{color:#8a919e}\
.card{background:#1d2026;border-radius:10px;padding:12px;margin-bottom:12px;display:flex;gap:16px}.card img{width:300px;border-radius:8px;background:#0e1013;display:block}.nopic{width:300px;height:150px;border-radius:8px;background:#0e1013;color:#4b5260;display:flex;align-items:center;justify-content:center;font-size:12px;flex:none}\
.body{flex:1;min-width:0}.t{display:flex;justify-content:space-between;color:#fff;font-weight:600}.t em{font-style:normal;font-weight:400;color:#8a919e;font-size:12px}.dot{display:inline-block;width:8px;height:8px;border-radius:4px;margin-right:8px}\
.error .dot{background:#e5534b}.warning .dot{background:#e0a030}.info .dot{background:#5b9bd5}.what{margin:8px 0;color:#b4bac6}.gap{font-size:12px;color:#5b9bd5}.fix{font-size:12px;color:#8a919e;margin-top:4px}.looks{margin-top:10px;display:flex;gap:6px}\
.hide{display:none!important}footer{padding:0 40px 24px;color:#6b7280;font-size:12px}";

const REPORT_JS: &str = "const q=s=>[...document.querySelectorAll(s)];let sev='all',txt='';\
function apply(){q('.card').forEach(c=>c.classList.toggle('hide',!((sev=='all'||c.dataset.sev==sev)&&c.textContent.toLowerCase().includes(txt))));\
q('section.g').forEach(g=>g.classList.toggle('hide',!g.querySelector('.card:not(.hide)')))}\
q('[data-sev]').filter(b=>b.tagName=='BUTTON').forEach(b=>b.onclick=()=>{sev=b.dataset.sev;q('button[data-sev]').forEach(x=>x.classList.toggle('on',x==b));apply()});\
document.getElementById('s').oninput=e=>{txt=e.target.value.toLowerCase();apply()};\
q('.looks button').forEach(b=>b.onclick=()=>{const c=b.closest('.card');c.querySelectorAll('img').forEach(i=>i.classList.toggle('hide',i.dataset.look!=b.dataset.look));c.querySelectorAll('.looks button').forEach(x=>x.classList.toggle('on',x==b))});";

/// The report as one page that stands alone: totals, filters, the problems by sub-model, and for each one the
/// pictures (JPEG, base64, one for each of `looks`, in the order of `issues`) when there are some.
pub fn render_html(model: &str, issues: &[Issue], files: &[String], pictures: &[Option<Vec<String>>], looks: &[&str]) -> String {
    let (errors, warnings, infos) = counts(issues);
    let mut out = format!("<!DOCTYPE html><html><head><meta charset=\"utf-8\"><title>{} — {}</title><style>{REPORT_CSS}</style></head><body>", esc(&t("dbg.title")), esc(model));
    let groups = by_file(issues);
    out.push_str(&format!("<header><div><h1>{}</h1><div class=\"sub\">{}</div></div></header>", esc(&t("dbg.title")), esc(model)));
    out.push_str(&format!("<div class=\"tot\"><div>{}<b style=\"color:#e5534b\">{errors}</b></div><div>{}<b style=\"color:#e0a030\">{warnings}</b></div><div>{}<b style=\"color:#5b9bd5\">{infos}</b></div><div>{}<b>{}</b></div></div>", t("dbg.severity_error"), t("dbg.severity_warning"), t("dbg.severity_info"), t("dbg.groups"), groups.len()));
    out.push_str("<div class=\"bar\"><span>");
    out.push_str(&esc(&t("dbg.severity")));
    out.push_str("</span>");
    for (k, label, on) in [("all", t("dbg.all"), true), ("error", t("dbg.severity_error"), false), ("warning", t("dbg.severity_warning"), false), ("info", t("dbg.severity_info"), false)] {
        out.push_str(&format!("<button data-sev=\"{k}\" class=\"{}\">{}</button>", if on { "on" } else { "" }, esc(&label)));
    }
    out.push_str("<input id=\"s\" placeholder=\"…\"></div><main><nav>");
    for (f, list) in &groups {
        out.push_str(&format!("<a href=\"#g{f}\"><span>{}</span><span>{}</span></a>", esc(&file_name(files, *f)), list.len()));
    }
    out.push_str("</nav><div style=\"flex:1;min-width:0\">");
    let index = |i: &Issue| issues.iter().position(|x| std::ptr::eq(x, i)).unwrap_or(0);
    for (f, list) in &groups {
        let own: Vec<Issue> = list.iter().map(|i| (*i).clone()).collect();
        let (e, w, n) = counts(&own);
        out.push_str(&format!("<section class=\"g\" id=\"g{f}\"><div class=\"gh\"><h2>{}</h2><small>{e} / {w} / {n}</small></div>", esc(&file_name(files, *f))));
        for i in list {
            let key = severity_key(i.severity);
            let place = i.line.map_or(String::new(), |l| format!("{}{}", if i.subject.is_empty() { "" } else { " · " }, esc(&ta("dbg.line", &[&l.to_string()]))));
            let pics = pictures.get(index(i)).and_then(|p| p.as_ref());
            out.push_str(&format!("<div class=\"card {key}\" data-sev=\"{key}\">"));
            match pics {
                Some(list) if !list.is_empty() => {
                    for (k, b64) in list.iter().enumerate() {
                        out.push_str(&format!("<img data-look=\"{0}\" class=\"{1}\" alt=\"\" src=\"data:image/jpeg;base64,{b64}\">", looks.get(k).unwrap_or(&""), if k == 0 { "" } else { "hide" }));
                    }
                }
                _ => out.push_str("<div class=\"nopic\">—</div>"),
            }
            out.push_str(&format!("<div class=\"body\"><div class=\"t\"><span><i class=\"dot\"></i>{}</span><em>{}</em></div><div class=\"what\">{}{place}</div>", esc(&t(&format!("dbg.{}", i.code))), i.code, esc(&i.subject)));
            if let Some(c) = i.category() {
                out.push_str(&format!("<div class=\"gap\">Δ{:.2} LDU · {}</div>", i.score.unwrap_or(0.0), esc(&t(&format!("dbg.gap_{c}")))));
            }
            if i.fix.is_some() {
                out.push_str(&format!("<div class=\"fix\">{}</div>", esc(&t("dbg.fixable"))));
            }
            if pics.is_some_and(|p| p.len() > 1) {
                out.push_str("<div class=\"looks\">");
                for (k, l) in looks.iter().enumerate() {
                    out.push_str(&format!("<button data-look=\"{l}\" class=\"{}\">{}</button>", if k == 0 { "on" } else { "" }, esc(&t(&format!("look.{l}")))));
                }
                out.push_str("</div>");
            }
            out.push_str("</div></div>");
        }
        out.push_str("</section>");
    }
    if issues.is_empty() {
        out.push_str(&format!("<p>{}</p>", esc(&t("dbg.clean"))));
    }
    out.push_str(&format!("</div></main><script>{REPORT_JS}</script></body></html>\n"));
    out
}

/// `tessera-studio check <model> [out.json|out.csv|out.txt]`: looks the model over without a window.
#[cfg(not(target_arch = "wasm32"))]
pub fn run_cli(args: &[String]) -> Result<(), String> {
    use crate::library::{find_ldraw, opt};
    let model = args.first().filter(|a| !a.starts_with("--")).ok_or("missing <model>")?;
    if !std::path::Path::new(model).exists() {
        return Err(format!("{model}: no such file"));
    }
    // the first plain argument after the model is the output file
    let flags_with_value = ["--format", "--ldraw", "--rebrickable", "--fail-on", "--lang", "--min", "--looks", "--thumbs"];
    let out = args.iter().skip(1).enumerate().find(|(k, a)| !a.starts_with("--") && !args.get(*k).is_some_and(|p| flags_with_value.contains(&p.as_str()))).map(|(_, a)| a.clone());
    let format = match opt(args, "--format") {
        Some(f) => Format::parse(f).ok_or(format!("unknown format `{f}` (json, csv, text, html)"))?,
        None => out.as_deref().map_or(Format::Text, Format::from_path),
    };
    let fail_on = opt(args, "--fail-on").unwrap_or("error");
    if !["error", "warning", "never"].contains(&fail_on) {
        return Err(format!("--fail-on takes error, warning or never, not `{fail_on}`"));
    }
    let ldraw = find_ldraw(opt(args, "--ldraw"))?;
    let mut data = crate::modes::edit::Data::open_checked(model, &ldraw, opt(args, "--rebrickable").map(std::path::Path::new))?;
    let (issues, files) = data.take_issues();
    // `--min warning` leaves the infos out of the list (and the counts), `--min error` leaves only the errors
    let issues: Vec<Issue> = match opt(args, "--min") {
        None | Some("info") => issues,
        Some("warning") => issues.into_iter().filter(|i| i.severity != Severity::Info).collect(),
        Some("error") => issues.into_iter().filter(|i| i.severity == Severity::Error).collect(),
        Some(m) => return Err(format!("--min takes error, warning or info, not `{m}`")),
    };
    let name = std::path::Path::new(model).file_name().and_then(|n| n.to_str()).unwrap_or(model);
    let text = if format == Format::Html {
        // the pictures: `--looks color,bfc,facets` (the first is the one shown), `--thumbs N` of them for each sub-model (0: none)
        let names = opt(args, "--looks").unwrap_or("color");
        let mut looks: Vec<(&str, tessera_render::Look)> = Vec::new();
        for n in names.split(',') {
            looks.push(match n.trim() {
                "color" => ("color", tessera_render::Look::Color),
                "clay" => ("clay", tessera_render::Look::Clay),
                "bfc" => ("bfc", tessera_render::Look::Bfc),
                "facets" => ("facets", tessera_render::Look::Facets),
                other => return Err(format!("--looks takes color, clay, bfc, facets, not `{other}`")),
            });
        }
        let per_file: usize = opt(args, "--thumbs").map_or(Ok(8), |n| n.parse().map_err(|_| format!("--thumbs takes a number, not `{n}`")))?;
        let pictures = if per_file == 0 { Vec::new() } else { data.problem_pictures(&issues, &looks.iter().map(|l| l.1).collect::<Vec<_>>(), per_file, (520, 312))? };
        use base64::Engine;
        let encoded: Vec<Option<Vec<String>>> = pictures.into_iter().map(|p| p.map(|l| l.iter().map(|png| base64::engine::general_purpose::STANDARD.encode(png)).collect())).collect();
        render_html(name, &issues, &files, &encoded, &looks.iter().map(|l| l.0).collect::<Vec<_>>())
    } else {
        render(name, &issues, &files, format)
    };
    match &out {
        Some(path) => {
            std::fs::write(path, &text).map_err(|e| format!("{path}: {e}"))?;
            let (e, w, i) = counts(&issues);
            println!("{name}: {e} errors, {w} warnings, {i} infos -> {path}");
        }
        None => print!("{text}"),
    }
    let (e, w, _) = counts(&issues);
    match fail_on {
        "error" if e > 0 => Err(format!("{e} error(s)")),
        "warning" if e + w > 0 => Err(format!("{} problem(s)", e + w)),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tessera_core::Fix;

    fn issues() -> Vec<Issue> {
        vec![
            Issue { severity: Severity::Error, code: "missing_ref", file: 0, line: Some(3), subject: "nope.dat".into(), fix: None, score: None },
            Issue { severity: Severity::Warning, code: "color_not_official", file: 1, line: Some(7), subject: "3001.dat (4), a".into(), fix: Some(Fix::SetColor(1, 15)), score: None },
        ]
    }

    #[test]
    fn the_format_follows_the_file_name() {
        assert_eq!(Format::from_path("out.JSON"), Format::Json);
        assert_eq!(Format::from_path("out.csv"), Format::Csv);
        assert_eq!(Format::from_path("out.txt"), Format::Text);
        assert_eq!(Format::from_path("out"), Format::Text);
    }

    #[test]
    fn the_html_report_stands_alone_and_escapes_what_it_shows() {
        let files = vec![String::new(), "a<b>.ldr".to_string()];
        let pics = vec![None, Some(vec!["QUJD".to_string(), "REVG".to_string()])];
        let html = render_html("m.mpd", &issues(), &files, &pics, &["color", "bfc"]);
        assert!(html.starts_with("<!DOCTYPE html>") && !html.contains("http://") && !html.contains("https://"));
        assert!(html.contains("a&lt;b&gt;.ldr") && !html.contains("a<b>"));
        assert!(html.contains("data:image/jpeg;base64,QUJD") && html.contains("data-look=\"bfc\""));
        assert_eq!(Format::from_path("out.html"), Format::Html);
    }

    #[test]
    fn json_and_csv_carry_every_problem() {
        let files = vec![String::new(), "a.ldr".to_string()];
        let json: serde_json::Value = serde_json::from_str(&render("m.mpd", &issues(), &files, Format::Json)).unwrap();
        assert_eq!(json["summary"]["errors"], 1);
        assert_eq!(json["issues"][1]["fixable"], true);
        assert_eq!(json["issues"][1]["file"], "a.ldr");
        assert_eq!(json["groups"][1]["group"], "a.ldr");
        assert_eq!(json["groups"][1]["warnings"], 1);
        let csv = render("m.mpd", &issues(), &files, Format::Csv);
        assert_eq!(csv.lines().count(), 3);
        assert!(csv.contains("\"3001.dat (4), a\""), "a comma gets the field quoted");
    }
}
