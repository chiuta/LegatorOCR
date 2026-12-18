//! Stand-alone tools on pictures and text: table profile, thread dewarp, ink separation,
//! recto-verso show-through, copy fusion and collation, Romanian Cyrillic transliteration, and
//! propagation of hand corrections in a project. Each reads the inputs, writes its result and
//! ends the run; the usual pipeline is not started.

use super::Cli;
use anyhow::{bail, Context, Result};
use image::RgbImage;
use legatorocr_core::pipeline::{Page, PageImage};
use std::path::{Path, PathBuf};

fn load(p: &Path) -> Result<RgbImage> {
    Ok(legatorocr_engine::load_image(p)?.to_rgb8())
}

/// `DIR/<stem><suffix>.png` for an input; a `file.pdf#3` style input becomes `file_3`.
fn out_path(dir: &Path, input: &Path, suffix: &str) -> PathBuf {
    let name = input
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "page".into());
    let stem = match name.rsplit_once('.') {
        Some((s, ext)) if !s.is_empty() => match ext.split_once('#') {
            Some((_, frame)) => format!("{s}_{frame}"),
            None => s.to_string(),
        },
        _ => name.clone(),
    };
    dir.join(format!("{stem}{suffix}.png"))
}

fn save(img: RgbImage, dpi: u32, path: &Path, inputs: &[PathBuf]) -> Result<()> {
    // never write over a source picture
    if let Ok(c) = path.canonicalize() {
        if inputs
            .iter()
            .filter_map(|i| i.canonicalize().ok())
            .any(|i| i == c)
        {
            bail!(
                "{}: would overwrite an input; choose another output folder (-o)",
                path.display()
            );
        }
    }
    let pg = Page {
        image: PageImage::Rgb(img),
        dpi,
        skew_deg: 0.0,
        blank: false,
        split_index: None,
        content_box: None,
        layers: None,
    };
    legatorocr_engine::save_page_image(&pg, path)
        .with_context(|| format!("writing {}", path.display()))
}

fn out_dir(cli: &Cli) -> Result<&Path> {
    std::fs::create_dir_all(&cli.out_dir)
        .with_context(|| format!("creating {}", cli.out_dir.display()))?;
    Ok(&cli.out_dir)
}

/// Run the tool the command line asks for; `false` when it asks for none.
pub fn run(cli: &Cli) -> Result<bool> {
    let chosen = [
        cli.table_profile_make.is_some(),
        cli.table_apply.is_some(),
        cli.thread_dewarp,
        cli.split_inks,
        cli.verso_clean,
        cli.fuse_copies.is_some(),
        cli.collate.is_some(),
        cli.translit_ro_cyrillic,
        cli.propagate_examples.is_some(),
    ]
    .iter()
    .filter(|x| **x)
    .count();
    if chosen == 0 {
        return Ok(false);
    }
    if chosen > 1 {
        bail!("--table-profile-make, --table-apply, --thread-dewarp, --split-inks, --verso-clean, --fuse-copies, --collate, --translit-ro-cyrillic and --propagate-examples are separate tools: use one per run");
    }
    let dpi = cli.dpi.unwrap_or(300);

    if let Some(out) = &cli.propagate_examples {
        let Some(src) = &cli.project else {
            bail!("--propagate-examples needs --project IN.lgr")
        };
        if out
            .canonicalize()
            .ok()
            .is_some_and(|o| src.canonicalize().ok() == Some(o))
        {
            bail!(
                "--propagate-examples writes a new project: give a file other than {}",
                src.display()
            );
        }
        let mut p = legatorocr_engine::project::Project::load(src)?;
        let o = legatorocr_engine::propagate::propagate(&mut p);
        for n in &o.notes {
            println!("{n}");
        }
        for q in &o.proposals {
            let a = q.adjust_mm;
            println!(
                "  sheet {} ({}): adjust {},{},{},{}",
                q.sheet + 1,
                p.sheets[q.sheet].0.display(),
                a[0],
                a[1],
                a[2],
                a[3]
            );
        }
        p.save(out)?;
        println!(
            "wrote {} ({} sheet(s) changed; open it and check before use)",
            out.display(),
            o.proposals.len()
        );
        return Ok(true);
    }

    if cli.translit_ro_cyrillic {
        for f in &cli.inputs {
            let text = std::fs::read_to_string(f)
                .with_context(|| format!("{}: cannot read as UTF-8 text", f.display()))?;
            if legatorocr_engine::rocyr::cyrillic_share(&text) == 0.0 {
                eprintln!("{}: no Cyrillic letters, printed unchanged", f.display());
            }
            print!("{}", legatorocr_engine::rocyr::transliterate(&text));
        }
        return Ok(true);
    }

    if let Some(out) = &cli.table_profile_make {
        if cli.inputs.len() != 1 {
            bail!("--table-profile-make needs exactly one photograph of the blank sheet");
        }
        let paper = cli.phone_paper.as_deref().unwrap_or("A4");
        let mm = legatorocr_engine::files::paper_mm(paper).with_context(|| {
            format!(
                "--phone-paper {paper}: unknown paper (A4, A5, Letter, ... or WIDTHxHEIGHT in mm)"
            )
        })?;
        let img = load(&cli.inputs[0])?;
        let p = legatorocr_core::tableprofile::make(&img, (mm.0 as f32, mm.1 as f32)).context(
            "no sheet outline found: photograph a blank light sheet, fully inside the frame, on a darker table",
        )?;
        legatorocr_engine::write_atomic(out, p.to_text().as_bytes())?;
        let lo = p.gain.iter().cloned().fold(f32::MAX, f32::min);
        println!(
            "wrote {}: sheet {}x{} mm, {:.0} dpi, lens k1 {:.4}{}, darkest part of the sheet at {:.0} % of the brightest",
            out.display(),
            p.paper_mm.0,
            p.paper_mm.1,
            p.dpi,
            p.k1,
            if p.k1 == 0.0 { " (edges straight: no lens correction)" } else { "" },
            lo * 100.0
        );
        return Ok(true);
    }

    if let Some(f) = &cli.table_apply {
        let text =
            std::fs::read_to_string(f).with_context(|| format!("{}: cannot read", f.display()))?;
        let p = legatorocr_core::tableprofile::TableProfile::parse(&text).with_context(|| {
            format!(
                "{}: not a table profile (make one with --table-profile-make)",
                f.display()
            )
        })?;
        let dir = out_dir(cli)?;
        let mut bad = 0;
        for i in &cli.inputs {
            let img = load(i)?;
            match legatorocr_core::tableprofile::apply(&img, &p) {
                Some((o, d)) => {
                    let to = out_path(dir, i, "");
                    save(o, d, &to, &cli.inputs)?;
                    println!("{} -> {} ({d} dpi)", i.display(), to.display());
                }
                None => {
                    bad += 1;
                    eprintln!(
                        "{}: {}x{} px is not the shape the profile was made for ({}x{}); skipped",
                        i.display(),
                        img.width(),
                        img.height(),
                        p.img_w,
                        p.img_h
                    );
                }
            }
        }
        if bad > 0 && !cli.keep_going {
            bail!("{bad} picture(s) did not fit the profile");
        }
        return Ok(true);
    }

    if cli.thread_dewarp {
        let dir = out_dir(cli)?;
        for i in &cli.inputs {
            let img = load(i)?;
            let to = out_path(dir, i, "");
            match legatorocr_core::thread::dewarp_with_threads(&img) {
                Some((o, t, bent)) => {
                    save(o, dpi, &to, &cli.inputs)?;
                    println!(
                        "{} -> {} ({} thread(s){})",
                        i.display(),
                        to.display(),
                        t.len(),
                        if bent {
                            ", straightened"
                        } else {
                            ", already straight: thread only erased"
                        }
                    );
                }
                None => {
                    save(img, dpi, &to, &cli.inputs)?;
                    eprintln!(
                        "{}: no thread found, copied unchanged to {}",
                        i.display(),
                        to.display()
                    );
                }
            }
        }
        return Ok(true);
    }

    if cli.split_inks {
        let dir = out_dir(cli)?;
        for i in &cli.inputs {
            let s = legatorocr_core::inks::split_inks(&load(i)?);
            let (a, b) = (out_path(dir, i, ".print"), out_path(dir, i, ".ink"));
            save(s.print, dpi, &a, &cli.inputs)?;
            save(s.ink, dpi, &b, &cli.inputs)?;
            let fam: Vec<String> = legatorocr_core::inks::HUE_NAMES
                .iter()
                .zip(s.hues)
                .filter(|(_, n)| *n * 20 > s.coloured_px.max(1))
                .map(|(h, n)| {
                    format!(
                        "{h} {:.0} %",
                        n as f64 * 100.0 / s.coloured_px.max(1) as f64
                    )
                })
                .collect();
            println!(
                "{}: coloured ink on {:.2} % of the page{}{}",
                i.display(),
                s.coloured_px as f64 * 100.0 / s.total_px.max(1) as f64,
                if fam.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", fam.join(", "))
                },
                if s.regions.is_empty() {
                    String::new()
                } else {
                    format!(", {} area(s):", s.regions.len())
                }
            );
            for r in &s.regions {
                println!("  x {} y {} w {} h {}", r[0], r[1], r[2], r[3]);
            }
            println!("  wrote {} and {}", a.display(), b.display());
        }
        return Ok(true);
    }

    if cli.verso_clean {
        if cli.inputs.len() < 2 || !cli.inputs.len().is_multiple_of(2) {
            bail!("--verso-clean takes the pictures in pairs: recto verso [recto verso ...]");
        }
        let dir = out_dir(cli)?;
        for pair in cli.inputs.chunks(2) {
            let (r, v) = (load(&pair[0])?, load(&pair[1])?);
            let Some(c) = legatorocr_core::verso::clean_pair(&r, &v, cli.pair_max_shift) else {
                if cli.keep_going {
                    eprintln!(
                        "{} / {}: the two sides differ too much in size; skipped",
                        pair[0].display(),
                        pair[1].display()
                    );
                    continue;
                }
                bail!("{} / {}: the two sides differ too much in size (scan both sides the same way at the same resolution)", pair[0].display(), pair[1].display());
            };
            let (a, b) = (out_path(dir, &pair[0], ""), out_path(dir, &pair[1], ""));
            if a == b {
                bail!(
                    "{} and {} would be written to the same file",
                    pair[0].display(),
                    pair[1].display()
                );
            }
            save(c.recto, dpi, &a, &cli.inputs)?;
            save(c.verso, dpi, &b, &cli.inputs)?;
            if c.strength_recto == 0.0 && c.strength_verso == 0.0 {
                println!(
                    "{} / {}: no show-through found, written unchanged",
                    pair[0].display(),
                    pair[1].display()
                );
            } else {
                println!("{} / {}: show-through {:.0} % on the recto, {:.0} % on the verso (mirrored verso shifted {},{} px) -> {}, {}", pair[0].display(), pair[1].display(), c.strength_recto * 100.0, c.strength_verso * 100.0, c.shift.0, c.shift.1, a.display(), b.display());
            }
        }
        return Ok(true);
    }

    if cli.fuse_copies.is_some() || cli.collate.is_some() {
        if cli.inputs.len() != 2 {
            bail!("--fuse-copies and --collate need exactly two pictures of the same page: copy A, copy B");
        }
        let (a, b) = (load(&cli.inputs[0])?, load(&cli.inputs[1])?);
        let hint = "the two pictures could not be laid over each other (same page? same scale? try --pair-max-shift)";
        if let Some(out) = &cli.fuse_copies {
            let f =
                legatorocr_core::copies::fuse_copies(&a, &b, cli.pair_max_shift).context(hint)?;
            save(f.image, dpi, out, &cli.inputs)?;
            println!("wrote {}: {} pixel(s) taken from copy B ({} of {} blocks matched, {:.1} px off on average)", out.display(), f.from_b_px, f.reg.blocks_used, f.reg.blocks_total, f.reg.residual_px);
            if f.reg.blocks_used < 6 {
                eprintln!("warning: few blocks matched; the copies may not be the same page, check the result");
            }
            if !f.check.is_empty() {
                println!("{} place(s) where copy B has ink that copy A lacks (left as in A; look at them):", f.check.len());
                for r in &f.check {
                    println!("  x {} y {} w {} h {}", r[0], r[1], r[2], r[3]);
                }
            }
        }
        if let Some(out) = &cli.collate {
            let c = legatorocr_core::copies::collate(&a, &b, cli.pair_max_shift).context(hint)?;
            save(c.overlay, dpi, out, &cli.inputs)?;
            println!("wrote {} (red: only in A, blue: only in B); {} region(s) differ ({} of {} blocks matched, {:.1} px off on average)", out.display(), c.differences.len(), c.reg.blocks_used, c.reg.blocks_total, c.reg.residual_px);
            for d in &c.differences {
                println!(
                    "  x {} y {} w {} h {}: {} px only in A, {} px only in B",
                    d.bbox[0], d.bbox[1], d.bbox[2], d.bbox[3], d.only_a_px, d.only_b_px
                );
            }
        }
        return Ok(true);
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_names() {
        let d = Path::new("out");
        assert_eq!(
            out_path(d, Path::new("a/b/scan 01.jpg"), ""),
            d.join("scan 01.png")
        );
        assert_eq!(
            out_path(d, Path::new("book.pdf#12"), ".ink"),
            d.join("book_12.ink.png")
        );
        assert_eq!(
            out_path(d, Path::new("noext"), ".print"),
            d.join("noext.print.png")
        );
    }
}
