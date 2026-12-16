//! zwp_linux_dmabuf_v1 version 4: the feedback object (format table, main device, one tranche) that Chromium, Mesa and Xwayland use.
mod common;

use std::os::unix::fs::MetadataExt;

/// The `main_device` the server announces: the dma-heap's device number, 0 on a host without one.
fn main_device() -> u64 {
    std::fs::metadata("/dev/dma_heap/system").map(|m| m.rdev()).unwrap_or(0)
}

fn entries(table: &[u8]) -> Vec<(u32, u64)> {
    table.chunks(16).map(|e| (u32::from_le_bytes(e[0..4].try_into().unwrap()), u64::from_le_bytes(e[8..16].try_into().unwrap()))).collect()
}

#[test]
fn default_feedback_announces_the_render_device_and_every_format() {
    let server = common::spawn_dmabuf_server("twl-fb-default", (200, 100));
    let mut c = common::Client::connect(&server, false);
    let _fb = c.dmabuf_feedback(None);
    c.wait("done", |a| a.has("fb.done"));
    let dev = main_device();
    let (main, target) = (format!("fb.main {dev:x}"), format!("fb.target {dev:x}"));
    common::assert_order(&c.app.log, &["fb.table 288", &main, &target, "fb.flags", "fb.formats 18", "fb.tranche_done", "fb.done"]);
    let t = entries(&c.app.format_table);
    assert_eq!(t.len(), 18, "9 formats x (LINEAR, INVALID)");
    assert!(t.contains(&(0x3432_5258, 0)) && t.contains(&(0x3432_5241, 0x00ff_ffff_ffff_ffff)), "{t:x?}");
    // the tranche lists every table entry once
    let mut idx = c.app.tranche_indices.clone();
    idx.sort();
    assert_eq!(idx, (0..18).collect::<Vec<u16>>());
    server.alive();
}

#[test]
fn surface_feedback_is_the_same_and_can_be_asked_for_repeatedly() {
    let server = common::spawn_dmabuf_server("twl-fb-surface", (200, 100));
    let mut c = common::Client::connect(&server, false);
    let win = c.toplevel_filling(100, 50, 0xFF202020);
    let a = c.dmabuf_feedback(Some(&win.surface));
    c.wait("surface feedback", |x| x.has("fb.done"));
    let b = c.dmabuf_feedback(None);
    c.wait("a second one", |x| x.count("fb.done") == 2);
    assert_eq!(c.count(&format!("fb.main {:x}", main_device())), 2);
    a.destroy();
    b.destroy();
    c.pump();
    server.alive();
}

#[test]
fn the_format_table_is_sealed_and_matches_the_legacy_formats() {
    let server = common::spawn_dmabuf_server("twl-fb-sealed", (200, 100));
    let mut c = common::Client::connect(&server, false);
    let _fb = c.dmabuf_feedback(None);
    c.wait("done", |a| a.has("fb.done"));
    // what v3 clients are told through events is exactly what the table lists
    let legacy: Vec<(u32, u64)> = c.app.log.iter().filter_map(|l| {
        let mut p = l.strip_prefix("dmabuf.modifier ")?.split(' ');
        Some((u32::from_str_radix(p.next()?, 16).ok()?, u64::from_str_radix(p.next()?, 16).ok()?))
    }).collect();
    let mut table = entries(&c.app.format_table);
    table.sort();
    let mut legacy_sorted = legacy;
    legacy_sorted.sort();
    assert_eq!(legacy_sorted, table, "v3 modifier events and the v4 table list the same pairs");
    server.alive();
}
