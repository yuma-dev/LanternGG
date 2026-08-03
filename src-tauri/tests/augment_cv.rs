//! Parity test for the Rust augment-CV port against the same fixtures the Node harness uses
//! (`tests/augments/fixtures/*.png` + `*.json`). Runs the real detect → crop → WinRT-OCR →
//! match pipeline and scores layout / rarity / names against ground truth.
//!
//! Target (matches `node tests/augments/run.cjs`): layout 6/6, rarity 16/16, names 17/17.
//!
//! Windows-only (uses Windows.Media.Ocr). Run from `src-tauri/`:
//!   cargo test --test augment_cv -- --nocapture

#![cfg(windows)]

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;
use tauri_app_lib::augment_cv::{detect_screen, name_rect, Dict, Frame, Order};
use tauri_app_lib::augment_ocr::ocr_bgra;

fn repo_root() -> PathBuf {
    // CARGO_MANIFEST_DIR = .../src-tauri ; repo root is its parent.
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf()
}

#[test]
fn fixtures_match_ground_truth() {
    let root = repo_root();
    let fix = root.join("tests/augments/fixtures");
    let dict = Dict::from_json(
        &fs::read_to_string(root.join("data/augments.json")).expect("augments.json"),
        &fs::read_to_string(root.join("data/prismatic.json")).expect("prismatic.json"),
    )
    .expect("dict");

    let mut pngs: Vec<_> = fs::read_dir(&fix)
        .expect("fixtures dir")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "png"))
        .collect();
    pngs.sort();
    assert!(!pngs.is_empty(), "no fixtures found in {}", fix.display());

    let (mut layout_ok, mut layout_tot) = (0, 0);
    let (mut rar_ok, mut rar_tot) = (0, 0);
    let (mut name_ok, mut name_tot) = (0, 0);

    for png in &pngs {
        let base = png.file_stem().unwrap().to_string_lossy().to_string();
        let gt: Value = serde_json::from_str(
            &fs::read_to_string(png.with_extension("json")).expect("gt json"),
        )
        .expect("parse gt");
        let exp_cards = gt["cards"].as_array().cloned().unwrap_or_default();
        let exp_layout = gt["layout"].as_str().unwrap_or("3card");

        let img = image::open(png).expect("decode png").to_rgba8();
        let (w, h) = (img.width() as i32, img.height() as i32);
        let frame = Frame { buf: img.as_raw(), w, h, order: Order::Rgba };

        let det = detect_screen(&frame);
        let got_layout = det.as_ref().map(|d| d.id).unwrap_or("none");
        layout_tot += 1;
        let l_ok = got_layout == exp_layout;
        if l_ok {
            layout_ok += 1;
        }

        // Bound to a local: inlining the `format!` makes it a temporary that is dropped before
        // `println!` reads it, which newer rustc rejects.
        let layout_note = if l_ok { String::new() } else { format!(" (exp {exp_layout})") };
        println!("\n{base}  [{got_layout}]{layout_note}");

        for (s, exp) in exp_cards.iter().enumerate() {
            let exp_name = exp["name"].as_str();
            let exp_rarity = exp["rarity"].as_str().unwrap_or("");
            let exp_kind = exp["kind"].as_str().unwrap_or("augment");

            let got = det.as_ref().and_then(|d| d.cards.iter().find(|c| c.slot == s));
            let got_rarity = got.map(|c| c.rarity.as_str()).unwrap_or("-");

            let text = match got {
                Some(card) => {
                    let r = name_rect(card, w, h);
                    let (cw, ch, buf) = frame.crop_bgra(r);
                    ocr_bgra(cw, ch, &buf).unwrap_or_default()
                }
                None => String::new(),
            };
            let m = got.and_then(|c| dict.best_match(&text, Some(&c.rarity)));
            let got_name = m.as_ref().map(|h| h.name.as_str());

            if exp_kind != "action" {
                rar_tot += 1;
                if got_rarity == exp_rarity {
                    rar_ok += 1;
                }
            }
            name_tot += 1;
            let n_ok = exp_name == got_name;
            if n_ok {
                name_ok += 1;
            }

            println!(
                "  {} slot{s}  {:<10} ocr={:?} -> {}  [exp {}]",
                if n_ok { "PASS" } else { "FAIL" },
                if got_rarity == exp_rarity || exp_kind == "action" {
                    got_rarity.to_string()
                } else {
                    format!("{got_rarity}!={exp_rarity}")
                },
                text.chars().take(46).collect::<String>(),
                got_name.unwrap_or("(none)"),
                exp_name.unwrap_or("∅"),
            );
        }
    }

    println!("\n──────────────────────────────");
    println!("layout: {layout_ok}/{layout_tot}");
    println!("rarity: {rar_ok}/{rar_tot}");
    println!("names:  {name_ok}/{name_tot}");

    assert_eq!(layout_ok, layout_tot, "layout detection regressed");
    assert_eq!(rar_ok, rar_tot, "rarity classification regressed");
    assert_eq!(name_ok, name_tot, "name matching regressed");
}
