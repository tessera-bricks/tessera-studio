//! `tessera-studio export <model> <out.glb|out.obj> [--ldraw DIR]`: writes the model as glTF binary
//! or Wavefront OBJ (+ `.mtl` next to it), chosen by the extension of the output file.
//! `tessera-studio bom <model> [out.csv] [--ldraw DIR]`: the bill of materials, printed or as CSV.

use crate::library::{find_ldraw, load_model, opt};
use std::path::Path;
use std::time::Instant;

pub fn run(args: &[String]) -> Result<(), String> {
    let model = args.first().ok_or("missing <model>")?;
    let out = args.get(1).ok_or("missing <out.glb|out.obj>")?;
    let ldraw = find_ldraw(opt(args, "--ldraw"))?;
    let mut l = load_model(Path::new(model), &ldraw)?;
    let t = Instant::now();
    let ext = Path::new(out).extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    let size = match ext.as_str() {
        "obj" => {
            let mtl_path = Path::new(out).with_extension("mtl");
            let mtl_name = mtl_path.file_name().and_then(|n| n.to_str()).unwrap_or("model.mtl").to_string();
            let (obj, mtl) = tessera_core::export_obj(&mut l.builder, &l.colors, &l.model, &mtl_name)?;
            std::fs::write(out, &obj).map_err(|e| format!("{out}: {e}"))?;
            std::fs::write(&mtl_path, &mtl).map_err(|e| format!("{}: {e}", mtl_path.display()))?;
            obj.len() + mtl.len()
        }
        "glb" | "" => {
            let glb = tessera_core::export_glb(&mut l.builder, &l.colors, &l.model)?;
            std::fs::write(out, &glb).map_err(|e| format!("{out}: {e}"))?;
            glb.len()
        }
        other => return Err(format!("unknown output format `.{other}` (use .glb or .obj)")),
    };
    println!(
        "{}: {} parts, {} assemblies, {} steps -> {out} ({:.1} MB, {:?})",
        l.model.name,
        l.model.piece_count(),
        l.model.nodes.len(),
        l.model.step_count,
        size as f64 / 1e6,
        t.elapsed()
    );
    Ok(())
}

/// Bill of materials: a table on stdout, or a CSV file when `out.csv` is given.
pub fn run_bom(args: &[String]) -> Result<(), String> {
    let model = args.first().ok_or("missing <model>")?;
    let out = args.get(1).filter(|a| !a.starts_with("--"));
    let ldraw = find_ldraw(opt(args, "--ldraw"))?;
    let l = load_model(Path::new(model), &ldraw)?;
    let lines = tessera_core::bom(&l.model);
    if let Some(out) = out {
        std::fs::write(out, tessera_core::bom_csv_with(&lines, &l.colors, &l.substitutes)).map_err(|e| format!("{out}: {e}"))?;
        println!("{}: {} references, {} pieces -> {out}", l.model.name, lines.len(), tessera_core::bom_total(&lines));
    } else {
        for b in &lines {
            let name = l.colors.get(&b.color).map_or("", |c| c.name.as_str());
            println!("{:>5} x {:<20} {:>4} {}", b.count, b.part, b.color, name);
        }
        println!("{} references, {} pieces", lines.len(), tessera_core::bom_total(&lines));
    }
    Ok(())
}
