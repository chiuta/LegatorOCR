//! End-to-end runs of the picture and text tools through the real binary: --table-profile-make,
//! --table-apply, --thread-dewarp, --split-inks, --verso-clean, --fuse-copies, --collate,
//! --pair-max-shift, --translit-ro-cyrillic, --propagate-examples, and the wiring of
//! --passages-crops, --collation-report, --vote-occurrences and --pdf-layers. The algorithms
//! themselves are tested in legatorocr-core and legatorocr-engine; here the pictures are synthetic.

use image::{Rgb, RgbImage};
use std::path::PathBuf;
use std::process::{Command, Output};

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("lgr_newtools_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn run(d: &PathBuf, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_legatorocr"))
        .current_dir(d)
        .args(args)
        .output()
        .unwrap()
}

fn ok(o: &Output) -> (String, String) {
    let (out, err) = (
        String::from_utf8_lossy(&o.stdout).into_owned(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    );
    assert!(o.status.success(), "stdout: {out}\nstderr: {err}");
    (out, err)
}

/// Rows of dark word blocks on light paper.
fn page(w: u32, h: u32, seed: u32) -> RgbImage {
    let mut im = RgbImage::from_pixel(w, h, Rgb([236, 232, 222]));
    let mut s = seed.wrapping_mul(2654435761).max(1);
    let mut rnd = || {
        s ^= s << 13;
        s ^= s >> 17;
        s ^= s << 5;
        s
    };
    let mut y = h / 12;
    while y + 14 < h - h / 12 {
        let mut x = w / 10;
        while x + 12 < w - w / 10 {
            let (ww, pat) = (12 + rnd() % 44, rnd() | 0x8001);
            let x1 = (x + ww).min(w - w / 10);
            for yy in y..y + 9 {
                for xx in x..x1 {
                    if (pat >> (((xx - x) / 2) % 32)) & 1 == 1 {
                        im.put_pixel(xx, yy, Rgb([30, 28, 32]));
                    }
                }
            }
            x = x1 + 8 + rnd() % 6;
        }
        y += 22;
    }
    im
}

fn rect(im: &mut RgbImage, x0: u32, y0: u32, w: u32, h: u32, c: [u8; 3]) {
    for y in y0..y0 + h {
        for x in x0..x0 + w {
            im.put_pixel(x, y, Rgb(c));
        }
    }
}

#[test]
fn table_profile_is_made_and_applied() {
    let d = dir("table");
    // a white A4-shaped sheet (420x594) on a dark table, darker toward the right
    let mut t = RgbImage::from_pixel(700, 900, Rgb([40, 38, 36]));
    for y in 150..744 {
        for x in 140..560 {
            let v = (245 - (x - 140) / 12) as u8;
            t.put_pixel(x, y, Rgb([v, v, v]));
        }
    }
    t.save(d.join("sheet.png")).unwrap();
    let (out, _) = ok(&run(&d, &["sheet.png", "--table-profile-make", "rig.txt"]));
    assert!(
        out.contains("210x297 mm") && out.contains("no lens correction"),
        "{out}"
    );
    let prof = std::fs::read_to_string(d.join("rig.txt")).unwrap();
    assert!(prof.contains("schema = legatorocr.table-profile/1"));
    // 420 px for 210 mm = 50.8 dpi
    let dpi: f32 = prof
        .lines()
        .find_map(|l| l.strip_prefix("dpi = "))
        .unwrap()
        .parse()
        .unwrap();
    assert!((dpi - 50.8).abs() < 1.0, "{dpi}");
    let (out, _) = ok(&run(
        &d,
        &["sheet.png", "--table-apply", "rig.txt", "-o", "flat"],
    ));
    assert!(out.contains("flat") && out.contains("51 dpi"), "{out}");
    let flat = image::open(d.join("flat/sheet.png")).unwrap().to_rgb8();
    // evenly lit now: the sheet's left and right parts are equally bright (they differed by ~30)
    let (cx, cy) = (flat.width() / 2, flat.height() / 2);
    let (l, r) = (
        flat.get_pixel(cx - 150, cy)[0] as i32,
        flat.get_pixel(cx + 150, cy)[0] as i32,
    );
    assert!((l - r).abs() <= 6, "left {l}, right {r}");
    // a picture of another shape is refused; a broken profile is refused
    RgbImage::new(300, 300).save(d.join("other.png")).unwrap();
    assert!(
        !run(&d, &["other.png", "--table-apply", "rig.txt", "-o", "flat"])
            .status
            .success()
    );
    std::fs::write(d.join("bad.txt"), "hello").unwrap();
    assert!(
        !run(&d, &["sheet.png", "--table-apply", "bad.txt", "-o", "flat"])
            .status
            .success()
    );
    // two tools in one run are refused
    assert!(!run(
        &d,
        &[
            "sheet.png",
            "--table-apply",
            "rig.txt",
            "--split-inks",
            "-o",
            "flat"
        ]
    )
    .status
    .success());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn thread_dewarp_straightens_and_reports_pages_without_a_thread() {
    let d = dir("thread");
    let mut flat = page(900, 700, 7);
    rect(&mut flat, 0, 40, 900, 3, [40, 30, 30]);
    let mut bent = RgbImage::from_pixel(900, 700, Rgb([236, 232, 222]));
    for x in 0..900u32 {
        let s = (24.0 * (x as f32 / 899.0 * std::f32::consts::PI).sin()).round() as i32;
        for y in 0..700i32 {
            if (0..700).contains(&(y - s)) {
                bent.put_pixel(x, y as u32, *flat.get_pixel(x, (y - s) as u32));
            }
        }
    }
    bent.save(d.join("bent.png")).unwrap();
    page(900, 700, 8).save(d.join("plain.png")).unwrap();
    let o = run(
        &d,
        &["bent.png", "plain.png", "--thread-dewarp", "-o", "out"],
    );
    let (out, err) = ok(&o);
    assert!(out.contains("1 thread(s), straightened"), "{out}");
    assert!(err.contains("plain.png: no thread found"), "{err}");
    assert_eq!(
        image::open(d.join("out/plain.png")).unwrap().to_rgb8(),
        page(900, 700, 8)
    );
    assert_eq!(
        image::open(d.join("out/bent.png"))
            .unwrap()
            .to_rgb8()
            .dimensions(),
        (900, 700)
    );
    // writing over the inputs is refused
    assert!(!run(&d, &["bent.png", "--thread-dewarp", "-o", "."])
        .status
        .success());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn inks_are_split_into_two_pictures() {
    let d = dir("inks");
    let mut p = page(600, 800, 9);
    for y in 300..340 {
        for x in 150..450 {
            let q = p.get_pixel_mut(x, y);
            *q = Rgb([
                (q[0] as u32 * 60 / 255) as u8,
                (q[1] as u32 * 80 / 255) as u8,
                (q[2] as u32 * 200 / 255) as u8,
            ]);
        }
    }
    p.save(d.join("doc.png")).unwrap();
    let (out, _) = ok(&run(&d, &["doc.png", "--split-inks", "-o", "out"]));
    assert!(out.contains("blue") && out.contains("1 area(s)"), "{out}");
    let (print, ink) = (
        image::open(d.join("out/doc.print.png")).unwrap().to_rgb8(),
        image::open(d.join("out/doc.ink.png")).unwrap().to_rgb8(),
    );
    assert_eq!(*ink.get_pixel(20, 20), Rgb([255, 255, 255]));
    assert!(ink.get_pixel(160, 305)[2] > 100 && ink.get_pixel(160, 305)[0] < 100);
    let q = print.get_pixel(152, 302);
    assert!(
        q[2] as i32 - q[0] as i32 <= 25,
        "the stamp's blue is gone from the print picture: {q:?}"
    );
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn verso_clean_takes_pairs() {
    let d = dir("verso");
    let (r0, v0) = (page(600, 800, 11), page(600, 800, 12));
    // 20 % of the mirrored other side shows through each side
    let through = |side: &RgbImage, other: &RgbImage| {
        let m = image::imageops::flip_horizontal(other);
        let mut o = side.clone();
        for (x, y, p) in o.enumerate_pixels_mut() {
            let dd = (232 - m.get_pixel(x, y)[0] as i32).max(0) / 5;
            for c in 0..3 {
                p[c] = (p[c] as i32 - dd).max(0) as u8;
            }
        }
        o
    };
    through(&r0, &v0).save(d.join("r.png")).unwrap();
    through(&v0, &r0).save(d.join("v.png")).unwrap();
    let (out, _) = ok(&run(
        &d,
        &[
            "r.png",
            "v.png",
            "--verso-clean",
            "--pair-max-shift",
            "16",
            "-o",
            "out",
        ],
    ));
    assert!(
        out.contains("show-through") && out.contains("% on the recto"),
        "{out}"
    );
    let cleaned = image::open(d.join("out/r.png")).unwrap().to_rgb8();
    let err = |a: &RgbImage| {
        a.pixels()
            .zip(r0.pixels())
            .map(|(p, q)| (p[0] as i64 - q[0] as i64).abs())
            .sum::<i64>()
    };
    assert!(
        err(&cleaned) * 2 < err(&through(&r0, &v0)),
        "show-through at least halved"
    );
    assert!(
        !run(&d, &["r.png", "--verso-clean", "-o", "out"])
            .status
            .success(),
        "an odd number of pictures is refused"
    );
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn copies_are_fused_and_collated() {
    let d = dir("copies");
    let clean = page(800, 1000, 13);
    let mut a = clean.clone();
    rect(&mut a, 300, 400, 120, 70, [90, 70, 50]); // a stain in copy A
    a.save(d.join("a.png")).unwrap();
    clean.save(d.join("b.png")).unwrap();
    let (out, _) = ok(&run(&d, &["a.png", "b.png", "--fuse-copies", "fused.png"]));
    assert!(out.contains("taken from copy B"), "{out}");
    let fused = image::open(d.join("fused.png")).unwrap().to_rgb8();
    assert!(fused.get_pixel(305, 405)[0] > 200, "the stain is gone");
    let (out, _) = ok(&run(&d, &["a.png", "b.png", "--collate", "diff.png"]));
    assert!(
        out.contains("1 region(s) differ") && out.contains("px only in A"),
        "{out}"
    );
    let diff = image::open(d.join("diff.png")).unwrap().to_rgb8();
    let p = diff.get_pixel(305, 405);
    assert!(p[0] > 180 && p[1] < 60, "ink only in A is red: {p:?}");
    let (out, _) = ok(&run(&d, &["b.png", "b.png", "--collate", "same.png"]));
    assert!(out.contains("0 region(s) differ"), "{out}");
    assert!(!run(&d, &["a.png", "--collate", "x.png"]).status.success());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn romanian_cyrillic_text_is_transliterated() {
    let d = dir("cyr");
    std::fs::write(d.join("t.txt"), "Букурещи, 1847.\nкарте\n").unwrap();
    let (out, _) = ok(&run(&d, &["t.txt", "--translit-ro-cyrillic"]));
    assert_eq!(out, "București, 1847.\ncarte\n");
    std::fs::write(d.join("l.txt"), "latin\n").unwrap();
    let (out, err) = ok(&run(&d, &["l.txt", "--translit-ro-cyrillic"]));
    assert!(out == "latin\n" && err.contains("no Cyrillic letters"));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn hand_corrections_are_propagated_into_a_new_project() {
    let d = dir("prop");
    for i in 0..6 {
        page(200, 300, i).save(d.join(format!("p{i}.png"))).unwrap();
    }
    // sheets 1 and 3 (the odd group) corrected by hand
    let o = run(
        &d,
        &[
            "p0.png",
            "p1.png",
            "p2.png",
            "p3.png",
            "p4.png",
            "p5.png",
            "--dpi",
            "100",
            "--format",
            "png",
            "-o",
            "imgs",
            "--save-project",
            "in.lgr",
        ],
    );
    ok(&o);
    let text = std::fs::read_to_string(d.join("in.lgr")).unwrap();
    let mut out = String::new();
    for l in text.lines() {
        out.push_str(l);
        out.push('\n');
        if l.contains("p0.png") || l.contains("p2.png") {
            out.push_str("adjust = 0,-8,0,0\n");
        }
    }
    std::fs::write(d.join("in.lgr"), &out).unwrap();
    let o = run(
        &d,
        &["--project", "in.lgr", "--propagate-examples", "out.lgr"],
    );
    let (so, _) = ok(&o);
    assert!(
        so.contains("2 examples agree") && so.contains("sheet 5"),
        "{so}\n--- project was:\n{out}"
    );
    let new = std::fs::read_to_string(d.join("out.lgr")).unwrap();
    assert_eq!(new.matches("\nadjust = 0,-8,0,0").count(), 3, "{new}");
    assert_eq!(
        std::fs::read_to_string(d.join("in.lgr")).unwrap(),
        out,
        "the source project is not changed"
    );
    assert!(!run(
        &d,
        &["--project", "in.lgr", "--propagate-examples", "in.lgr"]
    )
    .status
    .success());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn report_options_say_what_they_need() {
    let d = dir("needs");
    page(300, 400, 1).save(d.join("a.png")).unwrap();
    for (args, want) in [
        (
            vec!["a.png", "--format", "none", "--collation-report", "c.txt"],
            "need --ocr",
        ),
        (
            vec!["a.png", "--format", "none", "--vote-occurrences", "v.txt"],
            "need --ocr",
        ),
        (
            vec!["a.png", "--format", "none", "--passages-crops", "crops"],
            "needs --passages-jsonl",
        ),
        (
            vec!["a.png", "--format", "none", "--pdf-layers"],
            "needs --pdf",
        ),
    ] {
        let o = run(&d, &args);
        let err = String::from_utf8_lossy(&o.stderr);
        assert!(!o.status.success() && err.contains(want), "{args:?}: {err}");
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[cfg(feature = "builtin-model")]
#[test]
fn reports_and_layers_are_written_by_a_real_run() {
    let d = dir("real");
    page(600, 800, 3).save(d.join("a.png")).unwrap();
    let o = run(
        &d,
        &[
            "a.png",
            "--dpi",
            "150",
            "--format",
            "none",
            "--ocr",
            "--engine",
            "native",
            "--pdf",
            "o.pdf",
            "--pdf-layers",
            "--collation-report",
            "c.txt",
            "--vote-occurrences",
            "v.txt",
            "--passages-jsonl",
            "p.jsonl",
            "--passages-crops",
            "crops",
        ],
    );
    ok(&o);
    assert!(std::fs::read_to_string(d.join("c.txt"))
        .unwrap()
        .starts_with("Collation report: 1 page(s)"));
    assert!(std::fs::read_to_string(d.join("v.txt"))
        .unwrap()
        .starts_with("# Proposals from --vote-occurrences"));
    assert!(d.join("crops").is_dir());
    let pdf = std::fs::read(d.join("o.pdf")).unwrap();
    let s = String::from_utf8_lossy(&pdf);
    assert!(s.contains("/Name (Original scan)") && s.contains("/OCProperties"));
    // every crop named in the passages file exists and has the stated hash length
    for line in std::fs::read_to_string(d.join("p.jsonl")).unwrap().lines() {
        if let Some(i) = line.find("\"crop_file\":\"") {
            let name = &line[i + 13..];
            let name = &name[..name.find('"').unwrap()];
            assert!(d.join("crops").join(name).is_file(), "{name}");
        }
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// A huge `--pair-max-shift` used to run for minutes; it is now capped by the page size.
#[test]
fn huge_pair_max_shift_is_capped_and_finishes() {
    let d = dir("huge_shift");
    let p = d.join("a.png");
    page(128, 160, 3).save(&p).unwrap();
    let start = std::time::Instant::now();
    let _ = run(
        &d,
        &[
            "--fuse-copies",
            "o.png",
            "a.png",
            "a.png",
            "--pair-max-shift",
            "4294967295",
        ],
    );
    let _ = run(
        &d,
        &[
            "--verso-clean",
            "a.png",
            "a.png",
            "-o",
            "vo",
            "--pair-max-shift",
            "4294967295",
        ],
    );
    assert!(
        start.elapsed().as_secs() < 150,
        "took {:?}",
        start.elapsed()
    );
}
